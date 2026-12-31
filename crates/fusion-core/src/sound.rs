//! The Sound object: which samples play, on which channel, and for how long.
//!
//! The audio itself is decoded and mixed by the frontend from `sounds.fnac`.

use alloc::vec::Vec;

use crate::model::Game;

/// Channels are numbered from 1.
const CHANNELS: usize = 48;

/// One playing sample.
#[derive(Debug, Clone)]
pub struct SoundChannel {
    /// Different for every play, so the frontend can tell a restart.
    pub id: u32,
    /// Sound bank handle.
    pub handle: u32,
    /// Fusion channel number.
    pub slot: i32,
    pub position_ms: f64,
    /// Number of times the events moved the play head.
    pub seeks: u32,
    pub duration_ms: f64,
    /// Plays left after this one, -1 = forever.
    pub loops_left: i32,
    /// 0-100.
    pub volume: i32,
    /// -100 left, 0 centre, 100 right.
    pub pan: i32,
    /// Playback rate in Hz.
    pub frequency: i32,
    /// The sample's own rate in Hz.
    pub rate: i32,
}

impl SoundChannel {
    /// Move the play head inside the sample.
    pub fn seek(&mut self, ms: f64) {
        self.position_ms = ms.clamp(0.0, self.duration_ms);
        self.seeks += 1;
    }
}

pub struct Sounds {
    pub playing: Vec<SoundChannel>,
    /// Samples that reached their end in the last update.
    pub ended: Vec<u32>,
    /// Every sample the events asked for, for the test report.
    pub history: Vec<u32>,
    /// Volume and pan belong to the channel: they stay for later plays and
    /// for the next frames.
    settings: [(i32, i32); CHANNELS],
    next_id: u32,
}

impl Default for Sounds {
    fn default() -> Self {
        Sounds {
            playing: Vec::new(),
            ended: Vec::new(),
            history: Vec::new(),
            settings: [(100, 0); CHANNELS],
            next_id: 1,
        }
    }
}

impl Sounds {
    /// Play a sample on a channel, replacing what the channel played before.
    /// `plays` is the number of times, 0 = forever.
    pub fn play(&mut self, game: &Game, handle: u32, slot: i32, plays: i32) {
        self.history.push(handle);
        let Some(&(volume, pan)) = self.settings.get((slot - 1) as usize) else { return };
        self.stop(slot);
        let Some(sound) = game.sounds.iter().find(|s| s.handle == handle) else { return };
        if sound.duration_ms <= 0.0 {
            return;
        }
        self.playing.push(SoundChannel {
            id: self.next_id,
            handle,
            slot,
            position_ms: 0.0,
            seeks: 0,
            duration_ms: sound.duration_ms,
            loops_left: plays - 1,
            volume,
            pan,
            frequency: sound.rate as i32,
            rate: sound.rate as i32,
        });
        self.next_id = self.next_id.wrapping_add(1);
    }

    pub fn stop(&mut self, slot: i32) {
        self.playing.retain(|c| c.slot != slot);
    }

    pub fn stop_all(&mut self) {
        self.playing.clear();
    }

    pub fn channel(&self, slot: i32) -> Option<&SoundChannel> {
        self.playing.iter().find(|c| c.slot == slot)
    }

    /// First channel that plays this sample.
    pub fn sample(&self, handle: u32) -> Option<&SoundChannel> {
        self.playing.iter().find(|c| c.handle == handle)
    }

    pub fn samples_mut(&mut self, handle: u32) -> impl Iterator<Item = &mut SoundChannel> {
        self.playing.iter_mut().filter(move |c| c.handle == handle)
    }

    pub fn channel_mut(&mut self, slot: i32) -> Option<&mut SoundChannel> {
        self.playing.iter_mut().find(|c| c.slot == slot)
    }

    pub fn set_volume(&mut self, slot: i32, volume: i32) {
        let volume = volume.clamp(0, 100);
        if let Some(s) = self.settings.get_mut((slot - 1) as usize) {
            s.0 = volume;
        }
        if let Some(c) = self.channel_mut(slot) {
            c.volume = volume;
        }
    }

    pub fn set_pan(&mut self, slot: i32, pan: i32) {
        let pan = pan.clamp(-100, 100);
        if let Some(s) = self.settings.get_mut((slot - 1) as usize) {
            s.1 = pan;
        }
        if let Some(c) = self.channel_mut(slot) {
            c.pan = pan;
        }
    }

    /// Advance the play heads. Runs before the events, so a sample that ends
    /// now has already stopped when they test it.
    pub fn update(&mut self, elapsed_ms: f64) {
        let ended = &mut self.ended;
        ended.clear();
        self.playing.retain_mut(|c| {
            c.position_ms += elapsed_ms * f64::from(c.frequency) / f64::from(c.rate.max(1));
            while c.position_ms >= c.duration_ms {
                if c.loops_left == 0 {
                    ended.push(c.handle);
                    return false;
                }
                c.loops_left -= i32::from(c.loops_left > 0);
                c.position_ms -= c.duration_ms;
            }
            true
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SoundRef;

    #[test]
    fn channels_keep_their_volume_and_samples_end() {
        let sound = SoundRef { handle: 5, rate: 44100, duration_ms: 100.0, ..Default::default() };
        let game = Game { sounds: alloc::vec![sound], ..Default::default() };
        let mut s = Sounds::default();
        s.set_volume(3, 30);
        s.play(&game, 5, 3, 1);
        assert_eq!(s.channel(3).unwrap().volume, 30);
        s.update(60.0);
        assert!(s.sample(5).is_some());
        s.update(60.0);
        assert!(s.sample(5).is_none());
        assert_eq!(s.ended, [5]);
        s.update(1.0);
        assert!(s.ended.is_empty());
        s.play(&game, 5, 3, 0);
        s.channel_mut(3).unwrap().frequency = 88200;
        s.update(60.0);
        assert_eq!(s.channel(3).unwrap().position_ms, 20.0);
        s.update(1000.0);
        assert_eq!((s.playing.len(), s.playing[0].volume), (1, 30));
    }
}
