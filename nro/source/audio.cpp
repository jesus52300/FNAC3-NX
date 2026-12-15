// Sound output for the Nintendo Switch frontend.
//
// See audio.h. The Rust runtime keeps the play state (channel, volume, pan,
// frequency, position); this file turns that state into speaker samples:
//
//   sounds.fnac (Ogg Vorbis) -> stb_vorbis -> 48 kHz stereo s16 -> audout
//
// Decoding happens on the mixer thread, once per sample, and the result stays
// in a small cache. The mixer holds a copy of the runtime's sound list, so the
// event thread never sees a lock.

#include <malloc.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <switch.h>

#define STB_VORBIS_HEADER_ONLY
#include "stb_vorbis.c"

#include "audio.h"

#define OUT_RATE 48000
#define OUT_FRAMES 1024              // 1024 stereo frames = 4096 bytes = 0x1000
#define NUM_BUFFERS 4
#define MAX_ACTIVE 64
#define MAX_DECODED 6                // cached decoded samples
#define SOUND_MAGIC "FNACSND1"

struct BankEntry {
    uint32_t handle;
    const uint8_t* data;
    uint32_t size;
};

struct Decoded {
    bool used;
    uint32_t handle;
    int16_t* pcm;
    uint32_t frames;
    int rate;
    int channels;
};

static uint8_t* g_bank;
static BankEntry* g_entries;
static uint32_t g_entry_count;

static Decoded g_decoded[MAX_DECODED];

static Mutex g_lock;
static FnacSound g_active[MAX_ACTIVE];
static size_t g_active_count;

static AudioOutBuffer g_buffers[NUM_BUFFERS];
static int16_t* g_pcm[NUM_BUFFERS];
static Thread g_thread;
static volatile bool g_running;
static bool g_started;

static float g_mix[OUT_FRAMES * 2];

static uint32_t read_u32(const uint8_t* p) {
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) |
           ((uint32_t)p[3] << 24);
}

int audio_bank_count(void) {
    return (int)g_entry_count;
}

static const BankEntry* find_entry(uint32_t handle) {
    for (uint32_t i = 0; i < g_entry_count; i++) {
        if (g_entries[i].handle == handle) return &g_entries[i];
    }
    return NULL;
}

// Decode one sample, or return the copy already in the cache. `stb_vorbis`
// allocates the PCM with malloc; the cache owns it until it is evicted.
static const Decoded* decoded_sample(uint32_t handle) {
    for (int i = 0; i < MAX_DECODED; i++) {
        if (g_decoded[i].used && g_decoded[i].handle == handle) return &g_decoded[i];
    }
    const BankEntry* entry = find_entry(handle);
    if (!entry) return NULL;

    int channels = 0, rate = 0;
    short* pcm = NULL;
    int frames = stb_vorbis_decode_memory(entry->data, (int)entry->size, &channels, &rate, &pcm);
    if (frames <= 0 || !pcm) {
        if (pcm) free(pcm);
        return NULL;
    }
    // A sample that is playing now must not be evicted; a free slot is first,
    // then the first slot that no active sound uses.
    int slot = -1;
    for (int i = 0; i < MAX_DECODED && slot < 0; i++) {
        if (!g_decoded[i].used) slot = i;
    }
    for (int i = 0; i < MAX_DECODED && slot < 0; i++) {
        bool playing = false;
        for (size_t k = 0; k < g_active_count; k++) {
            if (g_decoded[i].handle == g_active[k].handle) {
                playing = true;
                break;
            }
        }
        if (!playing) slot = i;
    }
    if (slot < 0) slot = 0;

    if (g_decoded[slot].used) free(g_decoded[slot].pcm);
    g_decoded[slot].used = true;
    g_decoded[slot].handle = handle;
    g_decoded[slot].pcm = (int16_t*)pcm;
    g_decoded[slot].frames = (uint32_t)frames;
    g_decoded[slot].rate = rate;
    g_decoded[slot].channels = channels;
    return &g_decoded[slot];
}

// Mix every playing sound into `out`, `frames` stereo frames.
static void mix_block(int16_t* out, int frames) {
    memset(g_mix, 0, sizeof(float) * 2 * (size_t)frames);
    for (size_t k = 0; k < g_active_count; k++) {
        const FnacSound& s = g_active[k];
        if (s.volume <= 0) continue;
        const Decoded* d = decoded_sample(s.handle);
        if (!d || d->frames < 2) continue;

        // Play rate: the sample's own rate, or the frequency the events set.
        double step = (s.frequency > 0 ? (double)s.frequency : (double)d->rate) / (double)OUT_RATE;
        double pos = (double)s.position_ms * (double)d->rate / 1000.0;
        if (pos < 0) pos = 0;

        float volume = (float)s.volume / 100.0f;
        if (volume > 1.0f) volume = 1.0f;
        int pan = s.pan;
        if (pan < -100) pan = -100;
        if (pan > 100) pan = 100;
        float left = volume * (pan > 0 ? (100 - pan) / 100.0f : 1.0f);
        float right = volume * (pan < 0 ? (100 + pan) / 100.0f : 1.0f);
        int ch = d->channels < 1 ? 1 : d->channels;

        for (int i = 0; i < frames; i++) {
            uint32_t i0 = (uint32_t)pos;
            if (i0 + 1 >= d->frames) break;
            float f = (float)(pos - (double)i0);
            float l0 = (float)d->pcm[i0 * ch] / 32768.0f;
            float l1 = (float)d->pcm[(i0 + 1) * ch] / 32768.0f;
            float r0 = l0, r1 = l1;
            if (ch > 1) {
                r0 = (float)d->pcm[i0 * ch + 1] / 32768.0f;
                r1 = (float)d->pcm[(i0 + 1) * ch + 1] / 32768.0f;
            }
            float l = l0 + (l1 - l0) * f;
            float r = r0 + (r1 - r0) * f;
            g_mix[i * 2] += l * left;
            g_mix[i * 2 + 1] += r * right;
            pos += step;
        }
    }
    // Clamp instead of wrapping, so a loud mix distorts but does not crackle.
    for (int i = 0; i < frames * 2; i++) {
        float v = g_mix[i];
        if (v > 1.0f) v = 1.0f;
        if (v < -1.0f) v = -1.0f;
        out[i] = (int16_t)(v * 32767.0f);
    }
}

static void mixer_thread(void* unused) {
    (void)unused;
    while (g_running) {
        AudioOutBuffer* released = NULL;
        u32 count = 0;
        if (R_FAILED(audoutWaitPlayFinish(&released, &count, UINT64_MAX))) break;
        if (!released) continue;
        int frames = (int)(released->buffer_size / 4);
        if (frames > OUT_FRAMES) frames = OUT_FRAMES;
        mutexLock(&g_lock);
        mix_block((int16_t*)released->buffer, frames);
        mutexUnlock(&g_lock);
        released->data_size = released->buffer_size;
        audoutAppendAudioOutBuffer(released);
    }
}

bool audio_init(const char* sounds_path) {
    mutexInit(&g_lock);
    FILE* f = fopen(sounds_path, "rb");
    if (!f) return false;
    fseek(f, 0, SEEK_END);
    long size = ftell(f);
    fseek(f, 0, SEEK_SET);
    if (size <= 12) {
        fclose(f);
        return false;
    }
    g_bank = (uint8_t*)malloc((size_t)size);
    if (!g_bank) {
        fclose(f);
        return false;
    }
    if (fread(g_bank, 1, (size_t)size, f) != (size_t)size) {
        fclose(f);
        free(g_bank);
        g_bank = NULL;
        return false;
    }
    fclose(f);

    if (memcmp(g_bank, SOUND_MAGIC, 8) != 0) {
        free(g_bank);
        g_bank = NULL;
        return false;
    }
    uint32_t count = read_u32(g_bank + 8);
    g_entries = (BankEntry*)calloc(count ? count : 1, sizeof(BankEntry));
    if (!g_entries) {
        free(g_bank);
        g_bank = NULL;
        return false;
    }
    size_t p = 12;
    for (uint32_t i = 0; i < count; i++) {
        if (p + 4 > (size_t)size) break;
        uint32_t handle = read_u32(g_bank + p);
        p += 4;
        if (p + 4 > (size_t)size) break;
        uint32_t name_len = read_u32(g_bank + p);
        p += 4 + name_len;
        if (p + 4 > (size_t)size) break;
        uint32_t data_len = read_u32(g_bank + p);
        p += 4;
        if (p + data_len > (size_t)size) break;
        g_entries[g_entry_count].handle = handle;
        g_entries[g_entry_count].data = g_bank + p;
        g_entries[g_entry_count].size = data_len;
        g_entry_count++;
        p += data_len;
    }

    if (R_FAILED(audoutInitialize())) return false;
    for (int i = 0; i < NUM_BUFFERS; i++) {
        g_pcm[i] = (int16_t*)memalign(0x1000, OUT_FRAMES * 2 * sizeof(int16_t));
        if (!g_pcm[i]) return false;
        memset(g_pcm[i], 0, OUT_FRAMES * 2 * sizeof(int16_t));
        memset(&g_buffers[i], 0, sizeof(AudioOutBuffer));
        g_buffers[i].buffer = g_pcm[i];
        g_buffers[i].buffer_size = OUT_FRAMES * 2 * sizeof(int16_t);
        g_buffers[i].data_size = g_buffers[i].buffer_size;
    }
    if (R_FAILED(audoutStartAudioOut())) return false;
    for (int i = 0; i < NUM_BUFFERS; i++) audoutAppendAudioOutBuffer(&g_buffers[i]);

    g_running = true;
    if (R_FAILED(threadCreate(&g_thread, mixer_thread, NULL, NULL, 0x8000, 0x2C, -2))) {
        g_running = false;
        return false;
    }
    if (R_FAILED(threadStart(&g_thread))) {
        g_running = false;
        return false;
    }
    g_started = true;
    return true;
}

void audio_update(void) {
    if (!g_started) return;
    FnacSound tmp[MAX_ACTIVE];
    size_t n = fnac_sounds(tmp, MAX_ACTIVE);
    mutexLock(&g_lock);
    memcpy(g_active, tmp, n * sizeof(FnacSound));
    g_active_count = n;
    mutexUnlock(&g_lock);
}

void audio_shutdown(void) {
    if (!g_started) return;
    g_running = false;
    threadWaitForExit(&g_thread);
    threadClose(&g_thread);
    audoutExit();
    g_started = false;
}
