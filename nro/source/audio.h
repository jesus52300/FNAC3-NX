// Sound output for the Nintendo Switch frontend.
//
// The game's own Ogg Vorbis samples live in `sounds.fnac`. This module loads
// that file, decodes the samples the events play (stb_vorbis), and mixes them
// to the 48 kHz stereo output of libnx `audout`.

#pragma once

#include <stddef.h>
#include <stdint.h>

// One playing sound, filled by the Rust runtime (crates/fnac-runtime).
struct FnacSound {
    uint32_t id;  // different for every play
    uint32_t handle;
    int32_t volume;
    int32_t pan;
    int32_t frequency;
    int32_t looping;
    uint32_t seeks;  // changes when the events move the play head
    float position_ms;
};
static_assert(sizeof(FnacSound) == 32, "FnacSound layout matches Rust");

extern "C" {
// Rust side (crates/fnac-runtime). Returns the number written.
size_t fnac_sounds(FnacSound* out, size_t cap);
}

// Load `sounds.fnac`, start `audout` and the mixer thread. Returns false when
// the file is missing or not a sound bank; the game keeps running silently.
bool audio_init(const char* sounds_path);

// Copy the playing sounds from the runtime. Call once per frame after
// `fnac_tick()`, so the mixer thread never reads the runtime state directly.
// `volume` is the player's setting for the whole mix, 0-100.
void audio_update(int volume);

// Stop the mixer, `audout` and free the bank.
void audio_shutdown(void);

// Number of samples in the bank, for the boot log.
int audio_bank_count(void);
