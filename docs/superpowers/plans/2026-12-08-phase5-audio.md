# DeskPal Phase 5 (Audio) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Characters play a sound with their reminders. The sound comes from the character's pack WAV files, or from a built-in chime. It respects mute, master volume, per-character volume and priority. If anything goes wrong, the reminder is still shown as text only.

**Architecture:** Pure policy lives in `crates/deskpal-core/src/audio.rs`: effective volume, sound selection and the queue decision. A dedicated audio thread in `src-tauri/src/audio.rs` owns the rodio output stream, because `OutputStream` is not `Send`. Commands reach it over an `mpsc` channel. The reminder loop asks the player to play whenever it emits a reminder with text. Social events never play sound.

**Tech Stack:** Rust, `rodio` (new; default features off, `wav` feature only), Tauri 2, Svelte 5.

**Spec:** `C:\Users\adris\.claude\plans\pasted-content-id-278f-kita-a-modular-teapot-of-442fe735-777c-4e94-b1e2-6d8bf0893edd.md`, Phase 2 bullet "audio/player.rs": rodio queue, `overlap`/`sequential`, effective volume `(!global_mute) * master * instance`, priority interrupt (duck), fallback to text-only if a file is missing or corrupt. Phase 2 tests: "volume math; audio fallback".

## Global Constraints

- Gate: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `npx svelte-check --tsconfig ./tsconfig.json --fail-on-warnings` (0/0), `npm test`.
- Cargo env: `$env:Path = [Environment]::GetEnvironmentVariable('Path','User') + ';' + $env:Path`.
- Effective volume is `(!global_mute) * master_volume * instance_volume`, clamped to 0.0..=1.0.
- Audio failure must never block or delay the text bubble. That covers a missing file, a corrupt file and having no output device. Log it with `tracing::warn!` and continue.
- Social interactions stay voice-muted: priority 0 events never play sound.
- No `serde_json::Value` crosses IPC. Every mutating command publishes a `DomainEvent`. `src/shared/bindings.ts` is regenerated, never hand-edited.
- No new migration. `settings` is key-value, so the new key `audio_mode` needs no schema change. `character_instances.volume` already exists.
- Mark known shortcuts with `// shortcut: <limit>, <when to upgrade>`.
- Write UTF-8 without BOM.

## Rulings (decided while planning)

- **Playback runs in Rust with rodio, not in the webview.** WebView2's autoplay policy can block un-gestured `Audio.play()` in the overlay, and the spec names rodio. If this is wrong, the cost is a heavier binary (rodio + cpal).
- **"Duck" means interrupt:** a higher-priority sound stops the current sound and plays at once. True volume ducking needs mixing control, and the difference is inaudible for clips of 15 s or less. If wrong, add a fade later.
- **The built-in pack `pal_classic` gets a synthesized chime** for `alert` (two short sine tones, about 0.4 s) and plays nothing for other states. `pal_classic` has no WAV files, so without the chime most users would never hear anything.
- **`audio_mode` is a global setting** (`"sequential"` by default, or `"overlap"`), not per character.
- **Pack sound is chosen by the event's animation state** (`talk`, `alert`, …) through the manifest's `sounds` map. If the state has no sound, nothing plays.

## Review Focus

1. **There is no audio output device** (headless, or Bluetooth disconnected). The app must start and reminders must show, silently. Pinned in Task 2 (`player_without_device_is_noop`, using an injected failing stream factory).
2. **A WAV file was deleted after install, or is truncated.** The text still shows, and the error is logged once per play. Pinned in Task 2 (`corrupt_file_reports_error`).
3. **Mute is toggled while a sound is playing.** The current sound stops. Pinned in Task 2 (the `Stop` command is sent on a `SettingChanged` for `global_mute`).
4. **`master_volume` is outside 0..1 in the DB** (hand-edited). The volume must clamp, not panic or blast. Pinned in Task 1 (`effective_volume_clamps`).
5. **Many reminders fire in one tick** (several characters). In sequential mode, at most one sound plays. Same-priority sounds queue, and the queue is capped at 3 with the oldest dropped. Pinned in Task 1 (`sequential_queue_capped`).

---

### Task 1: Core audio policy

**Files:**
- Create: `crates/deskpal-core/src/audio.rs`
- Modify: `crates/deskpal-core/src/lib.rs`, and `crates/deskpal-core/src/models.rs`, which gains `AudioMode` and `Settings.audio_mode` and `SettingsPatch.audio_mode`

**Interfaces:**
- Produces, in `deskpal_core::audio`:
  - `effective_volume(global_mute: bool, master: f64, instance: f64) -> f32`. Each input is clamped to 0..=1, NaN counts as 0, and the result is the product.
  - `enum SoundRef { File(String), Chime }`, plus `select_sound(pack_id: &str, sounds: &BTreeMap<String,String>, state: &str) -> Option<SoundRef>`:
    - For `pal_classic`, `alert` gives `Chime`; any other state gives `None`.
    - For any other pack, `sounds.get(state)` gives `File(name)`.
  - `enum AudioMode { Sequential, Overlap }`. It derives serde with snake_case and specta `Type`, and its default is `Sequential`.
  - `struct Mixer { mode, playing: Option<u8 /*priority*/>, queue: VecDeque<(u8, T)> }`, generic over `T`. It has:
    - `Mixer::offer(&mut self, priority: u8, item: T) -> Decision<T>`, where `enum Decision<T> { PlayNow(T), Interrupt(T), Queued, Dropped }`.
    - `Mixer::finished(&mut self) -> Option<T>`, which returns the next queued item.
    - `const QUEUE_CAP: usize = 3`.
  - Rules:
    - `priority == 0` gives `Dropped`.
    - In `Overlap` mode, the result is always `PlayNow`.
    - In `Sequential` mode:
      - When nothing is playing, the result is `PlayNow`.
      - A higher priority than the one playing gives `Interrupt`.
      - Otherwise the item is queued and the result is `Queued`. When the queue is full, the oldest entry is dropped.

- [ ] **Step 1: Write the failing tests.**
  - `effective_volume_math`: `(false,0.8,0.5)` gives `0.4`, and `(true,0.8,0.5)` gives `0.0`.
  - `effective_volume_clamps`: `(false,1.7,-2.0)` gives `0.0`, `(false,2.0,1.0)` gives `1.0`, and `(false,f64::NAN,1.0)` gives `0.0`.
  - `select_builtin_chime_only_alert`.
  - `select_pack_sound_by_state`: an unknown state gives `None`.
  - `social_priority_dropped`: an offer with priority 0 gives `Dropped`.
  - `sequential_interrupts_higher_priority`: play 2, then offer 5, which gives `Interrupt`.
  - `sequential_queue_capped`: play 3, then offer 3 four times with items 1..4. The queue holds items 2, 3 and 4, and `finished()` returns 2.
  - `overlap_always_plays`.
  - `settings_audio_mode_default_and_parse`: `Settings::default().audio_mode == Sequential`, and `from_map` with `"audio_mode": "overlap"` gives `Overlap`.
- [ ] **Step 2: Run** `cargo test -p deskpal-core audio`. Expected: FAIL.
- [ ] **Step 3: Implement** the code above. `SettingsPatch.audio_mode: Option<AudioMode>` is persisted via `entries()`, like the other fields.
- [ ] **Step 4: Run the gate.** Expected: PASS.
- [ ] **Step 5: Commit** with `feat(audio): volume, sound selection and mixer policy`.

### Task 2: Audio player thread and reminder hook

**Files:**
- Create: `src-tauri/src/audio.rs`
- Modify: `src-tauri/Cargo.toml` (adds `rodio = { version = "0.20", default-features = false, features = ["wav"] }`, or whichever current version exposes `OutputStream::try_default`; adjust the API to match), `src-tauri/src/lib.rs`, `src-tauri/src/reminders.rs`

**Interfaces:**
- Consumes: Task 1 `effective_volume`, `select_sound`, `Mixer`, `AudioMode`, and `Settings.audio_mode`.
- Produces:
  - `pub struct AudioPlayer { tx: mpsc::Sender<Cmd> }`, managed in Tauri state.
  - `AudioPlayer::spawn(open: impl FnOnce() -> Result<Box<dyn Output>, String> + Send + 'static) -> AudioPlayer`. The factory is injected so tests can run without a device.
  - `AudioPlayer::play(&self, req: PlayReq)` with `PlayReq { sound: ResolvedSound /* Path(PathBuf) | Chime */, volume: f32, priority: u8, mode: AudioMode }`.
  - `AudioPlayer::stop_all(&self)`.
  - `trait Output { fn play(&mut self, sound: &ResolvedSound, volume: f32) -> Result<Box<dyn Playing>, String>; }` and `trait Playing { fn is_done(&self) -> bool; fn stop(&mut self); }`. The rodio implementation uses one `Sink` per sound. `Chime` is `SineWave(880)` for 0.15 s, then `SineWave(1320)` for 0.25 s, at amplitude 0.3.
  - The thread loop uses `recv_timeout(100ms)`, polls `is_done` on the playing set, and on finish calls `Mixer::finished()` to start the next queued item.
  - `fn resolve(packs_dir, pack_id, sounds_cache, state) -> Option<ResolvedSound>`. It reads `packs_dir/<id>/manifest.json` once per pack, caches it in a `HashMap<String, BTreeMap<String,String>>`, and drops the cache entry on `PackChanged`. Run `is_plain_name` on the file before joining the path.

- [ ] **Step 1: Write the failing tests** in `src-tauri/src/audio.rs` `#[cfg(test)]`, using a fake `Output` that records calls:
  - `player_without_device_is_noop`: the factory returns `Err`. `play` does not panic and returns immediately, and later `play`s are ignored.
  - `corrupt_file_reports_error`: the fake `Output::play` returns `Err`, and the player continues: the next `play` still reaches the output.
  - `sequential_waits_then_plays_next`: the fake `Playing` reports done after a flag flips, and the second sound starts only after that.
  - `resolve_rejects_bad_names`: a manifest sound `"../x.wav"`, or a missing manifest, gives `None`.
- [ ] **Step 2: Run** `cargo test -p deskpal-app audio`. Expected: FAIL.
- [ ] **Step 3: Implement** the player.
  - **Wiring:**
    - In `lib.rs` setup, spawn the player with the rodio factory. A device-open failure is logged once and gives a no-op player.
    - In `reminders.rs`, wherever a reminder `CharacterEvent` with non-empty text and `priority > 0` is emitted for a character, build a `PlayReq`:
      - the volume comes from `effective_volume(settings.global_mute, settings.master_volume, ch.volume)`;
      - skip the play when the volume is 0.
    - Subscribe on the bus: a `SettingChanged` whose key is `global_mute` or `*` calls `stop_all`, and `PackChanged` clears the cache.
  - The audio thread must never hold a lock that the reminder loop needs.
- [ ] **Step 4: Run the gate.** Expected: PASS. Then do a manual check with `npm run tauri dev`. Set a task deadline 1 minute ahead, and confirm the chime plays with the overdue/due-soon alert. Toggle mute and confirm silence.
- [ ] **Step 5: Commit** with `feat(audio): rodio player thread with text-only fallback`.

### Task 3: Audio settings UI

**Files:**
- Modify:
  - `src-tauri/src/ipc.rs`: `CharacterUpdate` gains `volume: f64`, validated to 0..=1 with field `volume`. A new command `play_test_sound(character_id: String)` plays that character's `alert` sound, or the chime, at the effective volume. It returns `false` when nothing can play: the player is a no-op, or the volume is 0.
  - `src/settings/App.svelte`: an "Audio mode" select (Sequential/Overlap) next to Master volume.
  - `src/settings/Packs.svelte`: a per-character volume slider (0..1, step 0.05) and a "Test sound" button. It shows "No sound (muted or no device)" when the command returns `false`.
  - Every `updateCharacter` caller (grep `src/`) passes `volume`.
  - `src/shared/bindings.ts`: regenerated.

**Interfaces:**
- Consumes: Task 2 `AudioPlayer`, `resolve`; Task 1 `effective_volume`.

- [ ] **Step 1: Write the failing test.** A Rust unit test, `character_update_rejects_volume_out_of_range`, checks that `1.5` gives `validation` with field `volume`. Put the validation in a pure helper so it can be tested without Tauri.
- [ ] **Step 2: Run** it. Expected: FAIL.
- [ ] **Step 3: Implement** the code above. Regenerate the bindings.
- [ ] **Step 4: Run the gate.** Expected: PASS. Then do a manual check: move the slider, press Test sound, and confirm the volume changes. Switch to Overlap and confirm two quick tests overlap.
- [ ] **Step 5: Commit** with `feat(audio): per-character volume, audio mode and test sound`.
