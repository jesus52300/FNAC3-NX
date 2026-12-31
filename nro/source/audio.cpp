// Sound output for the Nintendo Switch frontend.
//
// See audio.h. The Rust runtime keeps the play state (volume, pan, frequency,
// position); this file turns that state into speaker samples:
//
//   sounds.fnac (Ogg Vorbis) -> stb_vorbis -> 48 kHz stereo s16 -> audout
//
// Every playing sound has its own decoder and the mixer thread decodes only
// what the next output buffer needs. A long song then starts at once and never
// sits in memory as plain samples.

#include <malloc.h>
#include <stdio.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>

#include <switch.h>

#define STB_VORBIS_HEADER_ONLY
#include "stb_vorbis.c"

#include "audio.h"

#define OUT_RATE 48000
#define OUT_FRAMES 1024              // 1024 stereo frames = 4096 bytes = 0x1000
#define NUM_BUFFERS 6
#define MAX_VOICES 48                // channels of the Rust runtime
#define CHUNK_FRAMES 512             // decoded at once per voice
#define SOUND_MAGIC "FNACSND1"

struct BankEntry {
    uint32_t handle;
    const uint8_t* data;
    uint32_t size;
};

struct Voice {
    bool used;
    FnacSound state;
    stb_vorbis* decoder;  // NULL when the sample is broken
    int rate;             // of the sample
    int16_t chunk[CHUNK_FRAMES * 2];
    int chunk_frames, chunk_pos;
    // The output lies between these two sample frames.
    float from[2], to[2];
    double between;
};

static uint8_t* g_bank;
static BankEntry* g_entries;
static uint32_t g_entry_count;

static Mutex g_lock;
// The main thread adds and removes voices, the mixer thread plays them. Both
// hold g_lock for it.
static Voice g_voices[MAX_VOICES];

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

// Next sample frame of a voice, silence after the end.
static void next_frame(Voice& v, float out[2]) {
    out[0] = out[1] = 0.0f;
    if (!v.decoder) return;
    if (v.chunk_pos == v.chunk_frames) {
        v.chunk_pos = 0;
        v.chunk_frames = stb_vorbis_get_samples_short_interleaved(v.decoder, 2, v.chunk,
                                                                  CHUNK_FRAMES * 2);
        if (v.chunk_frames == 0 && v.state.looping) {
            stb_vorbis_seek_start(v.decoder);
            v.chunk_frames = stb_vorbis_get_samples_short_interleaved(v.decoder, 2, v.chunk,
                                                                      CHUNK_FRAMES * 2);
        }
        if (v.chunk_frames == 0) return;
    }
    out[0] = (float)v.chunk[v.chunk_pos * 2] / 32768.0f;
    out[1] = (float)v.chunk[v.chunk_pos * 2 + 1] / 32768.0f;
    v.chunk_pos++;
}

// Mix every playing sound into `out`, `frames` stereo frames.
static float g_master = 1.0f;  // guarded by g_lock
// The PC mix is too quiet for the Switch: the tape is at -37 dB.
static const float BOOST = 4.0f;

static void mix_block(int16_t* out, int frames) {
    memset(g_mix, 0, sizeof(float) * 2 * (size_t)frames);
    for (Voice& v : g_voices) {
        if (!v.used || !v.decoder) continue;
        const FnacSound& s = v.state;
        // Play rate: the sample's own rate, or the frequency the events set.
        double step = (double)(s.frequency > 0 ? s.frequency : v.rate) / OUT_RATE;
        float volume = (float)s.volume / 100.0f;
        float left = volume * (s.pan > 0 ? (100 - s.pan) / 100.0f : 1.0f);
        float right = volume * (s.pan < 0 ? (100 + s.pan) / 100.0f : 1.0f);
        for (int i = 0; i < frames; i++) {
            for (; v.between >= 1.0; v.between -= 1.0) {
                memcpy(v.from, v.to, sizeof(v.from));
                next_frame(v, v.to);
            }
            float t = (float)v.between;
            g_mix[i * 2] += (v.from[0] + (v.to[0] - v.from[0]) * t) * left;
            g_mix[i * 2 + 1] += (v.from[1] + (v.to[1] - v.from[1]) * t) * right;
            v.between += step;
        }
    }
    // Clamp like the PC game (its scares are far over full level), then boost.
    // The limiter turns loud parts down again, at most to the PC level, and
    // lets go in about 0.2 seconds.
    static float level = 1.0f;
    for (int i = 0; i < frames; i++) {
        float left = fminf(fmaxf(g_mix[i * 2], -1.0f), 1.0f) * BOOST;
        float right = fminf(fmaxf(g_mix[i * 2 + 1], -1.0f), 1.0f) * BOOST;
        level = fmaxf(fmaxf(fabsf(left), fabsf(right)), fmaxf(level * 0.9999f, 1.0f));
        float gain = g_master / level * 32767.0f;
        out[i * 2] = (int16_t)(left * gain);
        out[i * 2 + 1] = (int16_t)(right * gain);
    }
}

static void finish_buffer(AudioOutBuffer* buf) {
    int frames = (int)(buf->buffer_size / 4);
    if (frames > OUT_FRAMES) frames = OUT_FRAMES;
    mutexLock(&g_lock);
    mix_block((int16_t*)buf->buffer, frames);
    mutexUnlock(&g_lock);
    buf->data_size = buf->buffer_size;
    audoutAppendAudioOutBuffer(buf);
}

static void mixer_thread(void* unused) {
    (void)unused;
    while (g_running) {
        // audoutWaitPlayFinish returns ONE released AudioOutBuffer pointer;
        // `count` says how many are waiting, not how many pointers it wrote.
        // Treating it as an array reads other buffers (some still queued),
        // mixes into them and appends them twice. That corrupts the queue and
        // is heard as crackle. Take one buffer per call, then drain the rest.
        AudioOutBuffer* released = NULL;
        u32 count = 0;
        if (R_FAILED(audoutWaitPlayFinish(&released, &count, UINT64_MAX))) break;
        if (released && count > 0) finish_buffer(released);
        for (;;) {
            released = NULL;
            count = 0;
            if (R_FAILED(audoutGetReleasedAudioOutBuffer(&released, &count))) break;
            if (count == 0 || !released) break;
            finish_buffer(released);
        }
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
    // Above the main thread: a texture upload must not make the mixer miss a
    // buffer. stb_vorbis decodes with large arrays on the stack.
    if (R_FAILED(threadCreate(&g_thread, mixer_thread, NULL, NULL, 0x20000, 0x24, -2))) {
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

static Voice* find_voice(uint32_t id) {
    for (Voice& v : g_voices) {
        if (v.used && v.state.id == id) return &v;
    }
    return NULL;
}

void audio_update(int volume) {
    if (!g_started) return;
    FnacSound now[MAX_VOICES];
    size_t n = fnac_sounds(now, MAX_VOICES);

    // Open and close the decoders outside the lock.
    stb_vorbis* opened[MAX_VOICES] = {};
    stb_vorbis* closed[MAX_VOICES] = {};
    for (size_t i = 0; i < n; i++) {
        if (find_voice(now[i].id)) continue;
        const BankEntry* entry = find_entry(now[i].handle);
        if (entry) opened[i] = stb_vorbis_open_memory(entry->data, (int)entry->size, NULL, NULL);
    }

    mutexLock(&g_lock);
    g_master = (float)volume / 100.0f;
    for (int k = 0; k < MAX_VOICES; k++) {
        Voice& v = g_voices[k];
        bool playing = false;
        for (size_t i = 0; i < n; i++) playing |= v.state.id == now[i].id;
        if (v.used && !playing) {
            v.used = false;
            closed[k] = v.decoder;
        }
    }
    for (size_t i = 0; i < n; i++) {
        Voice* v = find_voice(now[i].id);
        bool move = v && v->state.seeks != now[i].seeks;
        if (!v) {
            // There is a free voice: the runtime has as many channels.
            for (v = g_voices; v->used; v++) {}
            v->used = true;
            v->decoder = opened[i];
            v->rate = opened[i] ? (int)stb_vorbis_get_info(opened[i]).sample_rate : OUT_RATE;
            move = now[i].position_ms > 0.0f;
            v->chunk_frames = v->chunk_pos = 0;
            v->between = 2.0;  // load both frames first
        }
        v->state = now[i];
        if (move && v->decoder) {
            stb_vorbis_seek(v->decoder, (unsigned)(now[i].position_ms * v->rate / 1000.0f));
            v->chunk_frames = v->chunk_pos = 0;
            v->between = 2.0;
        }
    }
    mutexUnlock(&g_lock);
    for (stb_vorbis* decoder : closed) {
        if (decoder) stb_vorbis_close(decoder);
    }
}

void audio_shutdown(void) {
    if (!g_started) return;
    g_running = false;
    threadWaitForExit(&g_thread);
    threadClose(&g_thread);
    audoutExit();
    g_started = false;
}
