//! Pure audio policy: effective volume, sound selection and the mixer rules.
//! Playback itself lives in the app shell.

use std::collections::{BTreeMap, VecDeque};

pub use crate::models::AudioMode;

pub const QUEUE_CAP: usize = 3;
const BUILTIN_PACK: &str = "pal_classic";

/// `(!global_mute) * master * instance`, each input clamped to 0..=1 (NaN counts as 0).
pub fn effective_volume(global_mute: bool, master: f64, instance: f64) -> f32 {
    if global_mute {
        return 0.0;
    }
    let c = |v: f64| if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) };
    (c(master) * c(instance)) as f32
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SoundRef {
    File(String),
    Chime,
}

pub fn select_sound(
    pack_id: &str,
    sounds: &BTreeMap<String, String>,
    state: &str,
) -> Option<SoundRef> {
    if pack_id == BUILTIN_PACK {
        return (state == "alert").then_some(SoundRef::Chime);
    }
    sounds.get(state).map(|f| SoundRef::File(f.clone()))
}

#[derive(Debug, PartialEq, Eq)]
pub enum Decision<T> {
    PlayNow(T),
    Interrupt(T),
    Queued,
    Dropped,
}

#[derive(Debug)]
pub struct Mixer<T> {
    pub mode: AudioMode,
    pub playing: Option<u8>,
    pub queue: VecDeque<(u8, T)>,
}

impl<T> Mixer<T> {
    pub fn new(mode: AudioMode) -> Self {
        Self {
            mode,
            playing: None,
            queue: VecDeque::new(),
        }
    }

    pub fn offer(&mut self, priority: u8, item: T) -> Decision<T> {
        if priority == 0 {
            return Decision::Dropped;
        }
        if self.mode == AudioMode::Overlap {
            return Decision::PlayNow(item);
        }
        match self.playing {
            None => {
                self.playing = Some(priority);
                Decision::PlayNow(item)
            }
            Some(p) if priority > p => {
                self.playing = Some(priority);
                Decision::Interrupt(item)
            }
            Some(_) => {
                if self.queue.len() >= QUEUE_CAP {
                    self.queue.pop_front();
                }
                self.queue.push_back((priority, item));
                Decision::Queued
            }
        }
    }

    /// Drops the queue and forgets the current sound.
    pub fn clear(&mut self) {
        self.queue.clear();
        self.playing = None;
    }

    /// Current sound ended; returns the next queued item to play, if any.
    pub fn finished(&mut self) -> Option<T> {
        match self.queue.pop_front() {
            Some((p, item)) => {
                self.playing = Some(p);
                Some(item)
            }
            None => {
                self.playing = None;
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Settings;

    #[test]
    fn effective_volume_math() {
        assert!((effective_volume(false, 0.8, 0.5) - 0.4).abs() < 1e-6);
        assert_eq!(effective_volume(true, 0.8, 0.5), 0.0);
    }

    #[test]
    fn effective_volume_clamps() {
        assert_eq!(effective_volume(false, 1.7, -2.0), 0.0);
        assert_eq!(effective_volume(false, 2.0, 1.0), 1.0);
        assert_eq!(effective_volume(false, f64::NAN, 1.0), 0.0);
    }

    #[test]
    fn select_builtin_chime_only_alert() {
        let none = BTreeMap::new();
        assert_eq!(
            select_sound("pal_classic", &none, "alert"),
            Some(SoundRef::Chime)
        );
        assert_eq!(select_sound("pal_classic", &none, "talk"), None);
    }

    #[test]
    fn select_pack_sound_by_state() {
        let m = BTreeMap::from([("talk".to_string(), "hi.wav".to_string())]);
        assert_eq!(
            select_sound("p", &m, "talk"),
            Some(SoundRef::File("hi.wav".into()))
        );
        assert_eq!(select_sound("p", &m, "sleep"), None);
    }

    #[test]
    fn social_priority_dropped() {
        let mut m = Mixer::new(AudioMode::Sequential);
        assert_eq!(m.offer(0, 1), Decision::Dropped);
        assert_eq!(m.playing, None);
    }

    #[test]
    fn sequential_interrupts_higher_priority() {
        let mut m = Mixer::new(AudioMode::Sequential);
        assert_eq!(m.offer(2, 1), Decision::PlayNow(1));
        assert_eq!(m.offer(5, 2), Decision::Interrupt(2));
    }

    #[test]
    fn sequential_queue_capped() {
        let mut m = Mixer::new(AudioMode::Sequential);
        m.offer(3, 0);
        for i in 1..=4 {
            assert_eq!(m.offer(3, i), Decision::Queued);
        }
        assert_eq!(m.queue.len(), QUEUE_CAP);
        assert_eq!(m.finished(), Some(2));
        assert_eq!(m.finished(), Some(3));
        assert_eq!(m.finished(), Some(4));
        assert_eq!(m.finished(), None);
        assert_eq!(m.playing, None);
    }

    #[test]
    fn clear_resets_queue_and_playing() {
        let mut m = Mixer::new(AudioMode::Sequential);
        m.offer(3, 0);
        m.offer(3, 1);
        m.clear();
        assert_eq!(m.playing, None);
        assert!(m.queue.is_empty());
        assert_eq!(m.offer(3, 2), Decision::PlayNow(2));
    }

    #[test]
    fn overlap_always_plays() {
        let mut m = Mixer::new(AudioMode::Overlap);
        assert_eq!(m.offer(1, 1), Decision::PlayNow(1));
        assert_eq!(m.offer(1, 2), Decision::PlayNow(2));
        assert_eq!(m.offer(0, 3), Decision::Dropped);
    }

    #[test]
    fn settings_audio_mode_default_and_parse() {
        assert_eq!(Settings::default().audio_mode, AudioMode::Sequential);
        let map = BTreeMap::from([("audio_mode".to_string(), serde_json::json!("overlap"))]);
        assert_eq!(Settings::from_map(&map).audio_mode, AudioMode::Overlap);
    }
}
