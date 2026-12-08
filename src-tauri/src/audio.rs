//! Audio player thread: owns the output device and applies the core `Mixer` rules.
//! Every failure (no device, missing or corrupt file) is logged and swallowed.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use deskpal_core::audio::{select_sound, AudioMode, Decision, Mixer, SoundRef};
use deskpal_core::pack::is_plain_name;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedSound {
    Path(PathBuf),
    Chime,
}

#[derive(Debug, Clone)]
pub struct PlayReq {
    pub sound: ResolvedSound,
    pub volume: f32,
    pub priority: u8,
    pub mode: AudioMode,
}

pub trait Output {
    fn play(&mut self, sound: &ResolvedSound, volume: f32) -> Result<Box<dyn Playing>, String>;
}

pub trait Playing {
    fn is_done(&self) -> bool;
    fn stop(&mut self);
}

enum Cmd {
    Play(PlayReq),
    Stop,
}

pub struct AudioPlayer {
    tx: mpsc::Sender<Cmd>,
    available: Arc<AtomicBool>,
}

impl AudioPlayer {
    /// The thread ends when this player (the only sender) is dropped.
    pub fn spawn(
        open: impl FnOnce() -> Result<Box<dyn Output>, String> + Send + 'static,
    ) -> AudioPlayer {
        let (tx, rx) = mpsc::channel();
        let available = Arc::new(AtomicBool::new(false));
        let flag = available.clone();
        std::thread::spawn(move || match open() {
            Ok(out) => {
                flag.store(true, Ordering::SeqCst);
                run(out, rx)
            }
            Err(e) => tracing::warn!(error = %e, "no audio output; sound disabled"),
        });
        AudioPlayer { tx, available }
    }

    /// False until the device opens, and for good if it fails to open.
    pub fn is_available(&self) -> bool {
        self.available.load(Ordering::SeqCst)
    }

    pub fn play(&self, req: PlayReq) {
        let _ = self.tx.send(Cmd::Play(req));
    }

    pub fn stop_all(&self) {
        let _ = self.tx.send(Cmd::Stop);
    }
}

fn run(mut out: Box<dyn Output>, rx: mpsc::Receiver<Cmd>) {
    let mut mixer: Mixer<PlayReq> = Mixer::new(AudioMode::Sequential);
    let mut playing: Vec<Box<dyn Playing>> = Vec::new();
    let start =
        |out: &mut Box<dyn Output>, playing: &mut Vec<Box<dyn Playing>>, r: PlayReq| match out
            .play(&r.sound, r.volume)
        {
            Ok(p) => playing.push(p),
            Err(e) => tracing::warn!(error = %e, sound = ?r.sound, "sound failed to play"),
        };
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Cmd::Play(req)) => {
                mixer.mode = req.mode;
                match mixer.offer(req.priority, req) {
                    Decision::PlayNow(r) => start(&mut out, &mut playing, r),
                    Decision::Interrupt(r) => {
                        playing.drain(..).for_each(|mut p| p.stop());
                        start(&mut out, &mut playing, r);
                    }
                    Decision::Queued | Decision::Dropped => {}
                }
            }
            Ok(Cmd::Stop) => {
                playing.drain(..).for_each(|mut p| p.stop());
                mixer.clear();
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        playing.retain(|p| !p.is_done());
        // Sequential: once the current sound ends (or failed to start), play the next queued one.
        while playing.is_empty() && mixer.playing.is_some() {
            match mixer.finished() {
                Some(r) => start(&mut out, &mut playing, r),
                None => break,
            }
        }
    }
}

/// Maps a character's pack + animation state to a playable sound.
/// Manifests are read once per pack and cached until `PackChanged`.
pub fn resolve(
    packs_dir: &Path,
    pack_id: &str,
    cache: &mut HashMap<String, BTreeMap<String, String>>,
    state: &str,
) -> Option<ResolvedSound> {
    if !cache.contains_key(pack_id) {
        cache.insert(pack_id.to_string(), read_sounds(packs_dir, pack_id));
    }
    match select_sound(pack_id, &cache[pack_id], state)? {
        SoundRef::Chime => Some(ResolvedSound::Chime),
        SoundRef::File(f) if is_plain_name(&f) => {
            Some(ResolvedSound::Path(packs_dir.join(pack_id).join(f)))
        }
        SoundRef::File(f) => {
            tracing::warn!(pack = %pack_id, file = %f, "rejecting unsafe sound file name");
            None
        }
    }
}

fn read_sounds(packs_dir: &Path, pack_id: &str) -> BTreeMap<String, String> {
    #[derive(serde::Deserialize)]
    struct Sounds {
        #[serde(default)]
        sounds: BTreeMap<String, String>,
    }
    if !is_plain_name(pack_id) {
        return BTreeMap::new();
    }
    std::fs::read(packs_dir.join(pack_id).join("manifest.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Sounds>(&b).ok())
        .map(|s| s.sounds)
        .unwrap_or_default()
}

/// The real device: one rodio `Sink` per sound; the stream lives on the audio thread.
pub fn open_rodio() -> Result<Box<dyn Output>, String> {
    let (stream, handle) = rodio::OutputStream::try_default().map_err(|e| e.to_string())?;
    Ok(Box::new(Rodio {
        _stream: stream,
        handle,
    }))
}

struct Rodio {
    _stream: rodio::OutputStream,
    handle: rodio::OutputStreamHandle,
}

impl Output for Rodio {
    fn play(&mut self, sound: &ResolvedSound, volume: f32) -> Result<Box<dyn Playing>, String> {
        use rodio::Source;
        let sink = rodio::Sink::try_new(&self.handle).map_err(|e| e.to_string())?;
        match sound {
            ResolvedSound::Path(p) => {
                let f = std::fs::File::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
                let dec = rodio::Decoder::new(std::io::BufReader::new(f))
                    .map_err(|e| format!("{}: {e}", p.display()))?;
                sink.append(dec);
            }
            ResolvedSound::Chime => {
                let tone = |hz: f32, secs: f32| {
                    rodio::source::SineWave::new(hz)
                        .take_duration(Duration::from_secs_f32(secs))
                        .amplify(0.3)
                };
                sink.append(tone(880.0, 0.15));
                sink.append(tone(1320.0, 0.25));
            }
        }
        sink.set_volume(volume);
        Ok(Box::new(RodioPlaying {
            sink,
            started: Instant::now(),
        }))
    }
}

/// Pack audio is capped at 15 s; past this a sink that never empties is treated as dead.
const MAX_SOUND: Duration = Duration::from_secs(16);

fn is_done_or_expired(empty: bool, elapsed: Duration) -> bool {
    empty || elapsed > MAX_SOUND
}

struct RodioPlaying {
    sink: rodio::Sink,
    started: Instant,
}

impl Playing for RodioPlaying {
    fn is_done(&self) -> bool {
        // shortcut: no device-change reopen, audio stays dead until restart
        let done = is_done_or_expired(self.sink.empty(), self.started.elapsed());
        if done {
            self.sink.stop();
        }
        done
    }
    fn stop(&mut self) {
        self.sink.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    type Log = Arc<Mutex<Vec<String>>>;

    struct Fake {
        log: Log,
        done: Arc<AtomicBool>,
        fail: Arc<AtomicBool>,
    }
    struct FakePlaying(Arc<AtomicBool>);
    impl Playing for FakePlaying {
        fn is_done(&self) -> bool {
            self.0.load(Ordering::SeqCst)
        }
        fn stop(&mut self) {}
    }
    impl Output for Fake {
        fn play(&mut self, s: &ResolvedSound, _v: f32) -> Result<Box<dyn Playing>, String> {
            // read `fail` before logging: the test flips it right after seeing the log entry
            let fail = self.fail.load(Ordering::SeqCst);
            self.log.lock().unwrap().push(format!("{s:?}"));
            if fail {
                return Err("corrupt".into());
            }
            Ok(Box::new(FakePlaying(self.done.clone())))
        }
    }

    fn req(name: &str) -> PlayReq {
        PlayReq {
            sound: ResolvedSound::Path(name.into()),
            volume: 1.0,
            priority: 50,
            mode: AudioMode::Sequential,
        }
    }

    fn fake() -> (AudioPlayer, Log, Arc<AtomicBool>, Arc<AtomicBool>) {
        let log = Log::default();
        let done = Arc::new(AtomicBool::new(false));
        let fail = Arc::new(AtomicBool::new(false));
        let f = Fake {
            log: log.clone(),
            done: done.clone(),
            fail: fail.clone(),
        };
        (AudioPlayer::spawn(move || Ok(Box::new(f))), log, done, fail)
    }

    fn wait_len(log: &Log, n: usize) -> bool {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(2) {
            if log.lock().unwrap().len() >= n {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn player_without_device_is_noop() {
        let p = AudioPlayer::spawn(|| Err("no device".into()));
        let t = Instant::now();
        p.play(req("a"));
        std::thread::sleep(Duration::from_millis(50));
        p.play(req("b"));
        p.stop_all();
        assert!(t.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn corrupt_file_reports_error() {
        let (p, log, _done, fail) = fake();
        fail.store(true, Ordering::SeqCst);
        p.play(req("bad"));
        assert!(wait_len(&log, 1));
        fail.store(false, Ordering::SeqCst);
        p.play(req("good"));
        assert!(wait_len(&log, 2));
        assert!(log.lock().unwrap()[1].contains("good"));
    }

    #[test]
    fn sequential_waits_then_plays_next() {
        let (p, log, done, _fail) = fake();
        p.play(req("one"));
        p.play(req("two"));
        assert!(wait_len(&log, 1));
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(log.lock().unwrap().len(), 1, "second must wait");
        done.store(true, Ordering::SeqCst);
        assert!(wait_len(&log, 2));
        assert!(log.lock().unwrap()[1].contains("two"));
    }

    #[test]
    fn done_when_empty_or_expired() {
        assert!(!is_done_or_expired(false, Duration::from_secs(1)));
        assert!(is_done_or_expired(true, Duration::from_secs(1)));
        assert!(!is_done_or_expired(false, MAX_SOUND));
        assert!(is_done_or_expired(
            false,
            MAX_SOUND + Duration::from_millis(1)
        ));
    }

    #[test]
    fn resolve_rejects_bad_names() {
        let dir = std::env::temp_dir().join(format!("deskpal-audio-{}", std::process::id()));
        let pack = dir.join("evil_pack");
        std::fs::create_dir_all(&pack).unwrap();
        std::fs::write(
            pack.join("manifest.json"),
            r#"{"sounds":{"alert":"../x.wav","talk":"hi.wav"}}"#,
        )
        .unwrap();
        let mut cache = HashMap::new();
        assert_eq!(resolve(&dir, "evil_pack", &mut cache, "alert"), None);
        assert_eq!(
            resolve(&dir, "evil_pack", &mut cache, "talk"),
            Some(ResolvedSound::Path(pack.join("hi.wav")))
        );
        assert_eq!(resolve(&dir, "missing_pack", &mut cache, "alert"), None);
        assert_eq!(
            resolve(&dir, "pal_classic", &mut cache, "alert"),
            Some(ResolvedSound::Chime)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
