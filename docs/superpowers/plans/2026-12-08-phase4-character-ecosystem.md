# DeskPal Phase 4 (v2.0 Character Ecosystem) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Users can import third-party character packs safely, drive DeskPal with configurable global hotkeys that degrade gracefully on conflict, and see nearby characters chat with each other briefly.

**Architecture:** Pure logic lives in `crates/deskpal-core`, with unit tests and a fake clock: manifest validation, hotkey parsing and conflict handling behind a `Registrar` trait, and the social evaluator. The pack importer touches the filesystem and zip, so it lives in `crates/deskpal-storage/src/packs.rs`, next to `backup.rs`. `src-tauri` holds thin IPC commands, a `pack` URI scheme that serves installed packs, the global-shortcut registrar, and the social step inside the reminder loop.

**Tech Stack:** Rust 2021 workspace, Tauri 2, rusqlite 0.43, tauri-specta rc.29, Svelte 5, vitest. New crate: `tauri-plugin-global-shortcut` 2. It is registered from Rust only, so no npm package is needed. PNG and WAV headers are parsed by hand (a few bytes each), so there is no `png` or `hound` crate.

**Spec:** `C:\Users\adris\.claude\plans\pasted-content-id-278f-kita-a-modular-teapot-of-442fe735-777c-4e94-b1e2-6d8bf0893edd.md`. It contains the section "Phase 4 — v2.0 Character Ecosystem", plus "Character Model — any shape" and "Scalability Foundations".

## Global Constraints

- Gate per task: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `npm run lint` (exit 1 comes only from the RTK filter, so confirm with `npx svelte-check --tsconfig ./tsconfig.json --fail-on-warnings`, which must report 0/0), and `npm test`.
- Rust commands need `$env:Path = [Environment]::GetEnvironmentVariable('Path','User') + ';' + $env:Path`.
- Write files as UTF-8 **without BOM**.
- No `serde_json::Value` crosses IPC. Use typed structs or `BTreeMap`s.
- tauri-specta commands throw on error. The frontend uses `try/catch` with `describeError`.
- Validate input at the IPC boundary, and return `IpcError{code,message,field}`.
- Every mutating command publishes a `DomainEvent`.
- Timestamps use `now_utc()` and `normalize_utc()`.
- Migration `004_character_packs.sql` is added, and `SUPPORTED_VERSION` becomes **4**. Migrations are append-only.
- After an IPC change, run `cargo test -p deskpal-app export_typescript_bindings` and commit `src/shared/bindings.ts`.
- Shortcut comments use the form `// shortcut: <limit>, <when to upgrade>`.
- Built-in pack `pal_classic` stays in `public/packs/`. It is never imported, deleted or overwritten.
- Importer stages, in order: (1) random staging dir; (2) traversal, absolute, and disallowed extensions; (3) manifest schema with `idle` mandatory and missing states filled from `fallback_state`; (4) PNG header dims == `columns×frame_width` / `rows×frame_height`; (5) audio container check, ≤ 2 MB, duration ≤ 15 s, otherwise dropped, so the pack becomes visual-only.
- Pack limits: zip ≤ 20 MB; ≤ 200 entries; total uncompressed ≤ 50 MB; frame w/h 16..=1024; `columns` 1..=64; image ≤ 4096×4096; `id` matches `^[a-z0-9_]{3,40}$`.
- Hotkeys: a modifier is required; a registration failure means `conflict` state; there is a tray fallback item and a notification that offers `suggested_fallback`.
- Social interactions: proximity 60–600 px, cooldown 15 min, max 6 s, voice muted, preempted by work and wellbeing events.

## Review Focus

1. **A zip-bomb pack**, meaning a small zip that inflates past 50 MB. It must be rejected before more than 50 MB is written. Pinned in Task 2 (`import_rejects_zip_bomb`).
2. **A pack whose `id` already exists, or equals `pal_classic`.** It must be rejected with code `conflict`, and the installed pack must stay untouched. Pinned in Task 2 (`import_rejects_existing_id`).
3. **A character uses a pack that is later deleted, or is missing after a backup restore.** The overlay must fall back to `pal_classic`, not show a blank screen. Pinned in Task 3 (`resolvePackBase` vitest).
4. **The `hotkeys_v2.json` file is malformed or hand-edited.** The app must start with defaults and mark every binding `invalid`, not panic. Pinned in Task 4 (`load_config_malformed_falls_back`).
5. **Two characters overlap (distance 0) or sit on different monitors.** No interaction may happen. Pinned in Task 6 (`no_interaction_when_overlapping_or_other_monitor`).

## Rulings (decided while planning)

- **VRM/glTF pack type is deferred.** No 3D renderer exists yet, and installing packs the overlay cannot draw helps nobody. The importer rejects `renderer != "sprite"` with code `unsupported`. If wrong, a later task adds the renderer and lifts the check.
- **Allowlist, not blacklist.** Only `manifest.json`, `*.png`, `*.wav`, `*.txt` and `*.md` are allowed. Everything else rejects the pack. SVG is excluded because it can carry script. This is stricter than the spec. If wrong, users with `.ogg` or `.mp3` sounds must convert to WAV.
- **Audio duration is checked only for WAV**, using `byte_rate` from the RIFF header. There is no audio playback yet, so kept sounds are stored but unused.
- **Packs are not part of the backup zip.** A restored DB may reference a missing pack, and the overlay falls back to `pal_classic`. If wrong, extend the backup format later.
- **Deleting a pack in use fails** with code `constraint`, which matches the persona/role behavior.
- **The hotkey "notification" is a character bubble** (`CharacterEvent` `alert`), because no OS notification plugin is installed. The tray item "Hotkey conflict — open settings" appears only while a conflict exists.
- **Modifier means Ctrl, Alt or Super.** Shift alone does not count, because Shift+letter would eat typing.
- **Social lines are a fixed Indonesian set in core**, with this marker: `// shortcut: fixed lines, move to persona templates when i18n lands`.
- **Social runs only while the user is active** (idle below the idle threshold), and only when no reminder went to either character in the last 60 s.
- **`HitRect` gains `id: String`**, so Rust knows each character's box for the distance math. There is one overlay window, so `monitor_id` comes from the DB row.

## File Structure

| File | Responsibility |
|---|---|
| `crates/deskpal-storage/migrations/004_character_packs.sql` (new) | `character_packs` table |
| `crates/deskpal-core/src/pack.rs` (new) | manifest types, `validate_manifest`, PNG/WAV header parsing |
| `crates/deskpal-storage/src/packs.rs` (new) | zip import pipeline, install, delete, list |
| `crates/deskpal-storage/tests/packs.rs` (new) | TC-V2-IMP-02/04/06 + Review Focus 1–2 |
| `crates/deskpal-core/src/hotkeys.rs` (new) | `Accelerator` parse, config, `Registrar`, `register_all`, `suggest_fallback` |
| `crates/deskpal-core/src/social.rs` (new) | social evaluator + preemption |
| `src-tauri/src/packs_protocol.rs` (new) | `pack://` URI scheme handler |
| `src-tauri/src/hotkeys.rs` (new) | global-shortcut `Registrar`, action dispatch, config file IO |
| `src-tauri/src/ipc.rs`, `lib.rs`, `tray.rs`, `reminders.rs` | commands, wiring |
| `src/overlay/renderer.ts` | `resolvePackBase`, fallback to `pal_classic` |
| `src/settings/Packs.svelte`, `src/settings/Hotkeys.svelte` (new) | UI tabs |

---

### Task 1: Migration 004 + manifest validator

**Files:**
- Create: `crates/deskpal-storage/migrations/004_character_packs.sql`, `crates/deskpal-core/src/pack.rs`
- Modify: `crates/deskpal-storage/src/migrations.rs` (append to `MIGRATIONS`), `crates/deskpal-storage/src/repo.rs`, `crates/deskpal-core/src/lib.rs`, `crates/deskpal-storage/src/lib.rs` (new `StorageError::Constraint(String)`), `src-tauri/src/ipc.rs` (map `Constraint` to code `constraint`), `crates/deskpal-storage/tests/storage.rs` and `tests/backup.rs` (hardcoded schema `3` becomes `SUPPORTED_VERSION`; the "newer" `4` becomes `SUPPORTED_VERSION + 1`)

**Interfaces:**
- Produces, in `deskpal_core::pack`:
  - `PackManifest` (serde, same shape as `public/packs/pal_classic/manifest.json`, plus optional `sounds: BTreeMap<String,String>` mapping state → file).
  - `StateSpec { row: u32, frames: u32, fps: u32, r#loop: bool, duration_ms: Option<u32> }`.
  - `validate_manifest(bytes: &[u8]) -> Result<PackManifest, ValidationError>`. It fills missing states from `fallback_state` and requires `idle`.
  - `png_dims(bytes: &[u8]) -> Option<(u32,u32)>`.
  - `wav_duration_ms(bytes: &[u8]) -> Option<u32>`.
  - `const PACK_STATES: [&str; 7]`.
- Produces, in `deskpal_storage::repo`:
  - `PackRow { id, name, renderer, version: u32, has_voice: bool, installed_at }`.
  - `insert_pack(conn, &PackRow)`, `list_packs(conn) -> Vec<PackRow>`, `delete_pack(conn, id)`. `delete_pack` fails with the new `StorageError::Constraint("pack in use")` (`pack_id` has no FK, so check explicitly) when any `character_instances.pack_id = id`.

- [ ] **Step 1: Write the failing tests.**
  - In `pack.rs` `#[cfg(test)]`:
    - `manifest_requires_idle`: a manifest without `idle` gives `Err` with field `states.idle`.
    - `manifest_fills_missing_states`: only `idle` given, so all 7 `PACK_STATES` are present and equal to `idle`.
    - `manifest_rejects_bad_id`: `"Bad-Id"` gives `Err` with field `id`.
    - `manifest_rejects_frame_out_of_range`: `frame_width` 8 gives `Err`.
    - `png_dims_reads_ihdr`: a hand-built 33-byte PNG signature + IHDR declaring 512×896 returns `Some((512,896))`; garbage returns `None`.
    - `wav_duration`: a 44-byte header with byte_rate 16000 and data size 32000 returns `Some(2000)`.
  - In `tests/storage.rs`:
    - Fresh DB gives `user_version == 4`.
    - `delete_pack_in_use_fails`.
- [ ] **Step 2: Run** `cargo test -p deskpal-core pack` and `cargo test -p deskpal-storage`. Expected: FAIL (no such module or table).
- [ ] **Step 3: Implement.**
  - SQL: `CREATE TABLE character_packs (id TEXT PRIMARY KEY, name TEXT NOT NULL, renderer TEXT NOT NULL, version INTEGER NOT NULL, has_voice INTEGER NOT NULL DEFAULT 0, installed_at TEXT NOT NULL)`.
  - Builtin `pal_classic` is **not** inserted, because it lives in `public/`.
  - Validator limits come from Global Constraints.
- [ ] **Step 4: Run the gate.** Expected: PASS. Any existing test asserting version 3 is updated to 4.
- [ ] **Step 5: Commit** with message `feat(packs): migration 004 and manifest validator`.

### Task 2: Pack importer (5 stages)

**Files:**
- Create: `crates/deskpal-storage/src/packs.rs`, `crates/deskpal-storage/tests/packs.rs`
- Modify: `crates/deskpal-storage/src/lib.rs`

**Interfaces:**
- Consumes: Task 1 `validate_manifest`, `png_dims`, `wav_duration_ms`, `insert_pack`, `list_packs`.
- Produces:
  - `pub struct ImportReport { pub pack: PackRow, pub warnings: Vec<String> }`.
  - `pub fn import_pack(db: &Db, packs_dir: &Path, zip_path: &Path) -> Result<ImportReport>`.
  - `pub fn remove_pack(db: &Db, packs_dir: &Path, id: &str) -> Result<()>`. It deletes the row first, which surfaces `constraint`, then the directory.
- New `StorageError` variants map to IPC codes: `Pack(String)` maps to `"pack"`, `Conflict(String)` maps to `"conflict"`, `Unsupported(String)` maps to `"unsupported"`.

- [ ] **Step 1: Write the failing tests** in `tests/packs.rs`. Build zips in-test with the `zip` crate.
  - `import_valid_pack_installs`: the dir `packs_dir/<id>/` holds `manifest.json` and the png, `list_packs` has 1 row, and no `.staging-*` dir remains.
  - `tc_v2_imp_02_rejects_traversal_absolute_and_disallowed_ext`: three zips, with entries `../evil.png`, `/abs.png` and `run.exe`. Each gives `Err(Pack)`, nothing is written outside `packs_dir`, and no staging dir remains.
  - `tc_v2_imp_04_rejects_png_dim_mismatch`: the manifest says 4 columns × 128 by 7 rows × 128, but the PNG IHDR says 500×896. Result: `Err(Pack)` with a message containing `512x896`.
  - `tc_v2_imp_06_drops_bad_audio`: the sounds are `talk.wav`, which is 20 s long, and `alert.wav`, which is over 2 MB. The import is `Ok`, `has_voice == false`, there are 2 warnings, and neither wav is in the installed dir.
  - `import_rejects_zip_bomb`: a single entry declaring 60 MB of zeros (deflate) gives `Err(Pack)`. Enforce the limit while streaming with `take(limit+1)`; do not trust the header size.
  - `import_rejects_existing_id`: the second import of the same id, and an id of `pal_classic`, both give `Err(Conflict)`, and the first install is unchanged.
  - `import_rejects_non_sprite`: `renderer: "vrm"` gives `Err(Unsupported)`.
- [ ] **Step 2: Run** `cargo test -p deskpal-storage --test packs`. Expected: FAIL.
- [ ] **Step 3: Implement.**
  - Staging is `packs_dir/.staging-<uuid v4>`. It is removed on every exit path; use a drop guard.
  - Entry names go through `enclosed_name()`.
  - Each entry must be a single component (no subdirectories).
  - Extension allowlist is per the Rulings.
  - On success, `fs::rename` staging → `packs_dir/<id>`, then `insert_pack`. If the insert fails, remove the dir.
- [ ] **Step 4: Run the gate.** Expected: PASS.
- [ ] **Step 5: Commit** with message `feat(packs): staged importer with traversal, dims and audio checks`.

### Task 3: Pack IPC, `pack://` protocol, overlay loading, Packs tab

**Files:**
- Create: `src-tauri/src/packs_protocol.rs`, `src/settings/Packs.svelte`
- Modify:
  - `src-tauri/src/ipc.rs`, `src-tauri/src/lib.rs`, `src-tauri/tauri.conf.json` (CSP)
  - `crates/deskpal-core/src/events.rs`
  - `src/overlay/renderer.ts`, `src/overlay/main.ts`
  - `src/settings/App.svelte`
  - `src/shared/bindings.ts` (regenerated)
- Test: `src/overlay/renderer.test.ts` (new)

**Interfaces:**
- Consumes: Task 2 `import_pack`, `remove_pack`, `list_packs`.
- Produces:
  - IPC `list_packs() -> Vec<PackInfo>`. `PackInfo { id, name, builtin: bool, has_voice: bool }`; `pal_classic` comes first with `builtin: true`.
  - IPC `import_pack(path: String) -> ImportResult { pack: PackInfo, warnings: Vec<String> }`. It runs on `spawn_blocking`.
  - IPC `delete_pack(id: String)`.
  - `DomainEvent::PackChanged { id }`.
  - Packs dir is `app_data_dir()/packs`, created at setup.
  - URL scheme `pack` serves `http://pack.localhost/<id>/<file>` on Windows (`pack://localhost/...` elsewhere).
  - TS: `resolvePackBase(packId: string, installed: string[]): string`.

- [ ] **Step 1: Write the failing vitest** `renderer.test.ts`:
  - `resolvePackBase("pal_classic", [])` gives `"/packs/pal_classic/"`.
  - `resolvePackBase("cat", ["cat"])` gives `"http://pack.localhost/cat/"`.
  - `resolvePackBase("gone", [])` gives `"/packs/pal_classic/"`.
- [ ] **Step 2: Run** `npm test`. Expected: FAIL.
- [ ] **Step 3: Implement.**
  - **Protocol handler:**
    - `register_uri_scheme_protocol("pack", …)`.
    - Path must be exactly `<id>/<file>`, with `id` matching the regex and `file` a single component with an allowlisted extension. Anything else gives 404.
    - Reads from the packs dir.
    - Sets `Content-Type` from the extension.
  - **CSP:** add `http://pack.localhost` to `img-src` and `connect-src`.
  - **Overlay:**
    - `loadPack` uses `resolvePackBase` with ids from `commands.listPacks()`.
    - If loading the manifest or image throws, retry once with `pal_classic`.
  - **Packs.svelte:**
    - List the packs.
    - "Import…" uses the dialog `open` filter `zip`, then calls `importPack` and shows warnings.
    - Delete is hidden for builtin packs.
    - A per-character pack `<select>`: add `pack_id: String` to `ipc::CharacterUpdate`. Valid values are `pal_classic` or a row in `list_packs`; anything else fails with `validation`, field `pack_id`.
    - An "Add character" button calls the new IPC `create_character(pack_id: String) -> CharacterInstance`. It reuses `repo::create_character(c, pack_id, "Pal", "persona_cheerful", &[])` and publishes `CharacterUpdated`. The overlay spawns the character on that event. Task 7's manual QA needs this.
  - **Overlay reload:** reload on `PackChanged` and `CharacterUpdated`.
- [ ] **Step 4: Run the gate, regenerate the bindings, and do a manual check.**
  - Run `npm run tauri dev`.
  - Import a test pack and assign it, and confirm it renders.
  - Delete it while assigned, and confirm the delete is refused.
- [ ] **Step 5: Commit** with message `feat(packs): pack protocol, import UI and overlay fallback`.

### Task 4: Hotkey core (parse, config, registrar, conflict)

**Files:**
- Create: `crates/deskpal-core/src/hotkeys.rs`
- Modify: `crates/deskpal-core/src/lib.rs`

**Interfaces:**
- Produces, in `deskpal_core::hotkeys`:
  - `Accelerator { ctrl, alt, shift, super_: bool, key: String }` with `parse(&str) -> Result<Accelerator, ValidationError>` and `Display`. The canonical order is `Ctrl+Alt+Shift+Super+Key`. Keys are `A`–`Z`, `0`–`9` and `F1`–`F24`, matched case-insensitively.
  - `HotkeyConfig { version: u32 /* 2 */, bindings: BTreeMap<String, String> }`, with `default()`:
    - `toggle_overlays` = `Ctrl+Alt+D`
    - `open_board` = `Ctrl+Alt+B`
    - `snooze_30` = `Ctrl+Alt+S`
  - `pub const ACTIONS: [&str; 3]`.
  - `load_config(text: Option<&str>) -> HotkeyConfig`. `None`, malformed input or the wrong version give `default()`.
  - `HotkeyStatus` is a serde-tagged enum: `Registered`, `Conflict { suggested_fallback: Option<String> }`, `Invalid { message: String }`.
  - `pub trait Registrar { fn register(&mut self, accel: &Accelerator) -> Result<(), String>; fn unregister_all(&mut self); }`.
  - `register_all(cfg: &HotkeyConfig, r: &mut impl Registrar) -> BTreeMap<String, HotkeyStatus>`.
  - `suggest_fallback(a: &Accelerator) -> Option<Accelerator>`. It adds Shift if absent, else adds Alt if absent, else returns `None`.

- [ ] **Step 1: Write the failing tests:**
  - `parse_requires_modifier`: `"D"` and `"Shift+D"` give `Err`; `"ctrl+alt+d"` gives `Ok` and displays `"Ctrl+Alt+D"`.
  - `parse_rejects_unknown_key`: `"Ctrl+Enterx"` gives `Err`.
  - `load_config_malformed_falls_back`: `Some("{oops")` gives a config equal to `default()`.
  - `duplicate_binding_invalid`: two actions on the same accelerator. The second action in `ACTIONS` order gives `Invalid`, and the registrar is called once.
  - `conflict_offers_fallback`: a mock registrar fails on `Ctrl+Alt+D`. Its status is `Conflict{suggested_fallback: Some("Ctrl+Alt+Shift+D")}`, and the other two are `Registered`. The fallback is **not** auto-registered.
  - `unknown_action_ignored`: the key `"foo"` in bindings does not appear in the result.
- [ ] **Step 2: Run** `cargo test -p deskpal-core hotkeys`. Expected: FAIL.
- [ ] **Step 3: Implement** the functions above.
- [ ] **Step 4: Run the gate.** Expected: PASS.
- [ ] **Step 5: Commit** with message `feat(hotkeys): accelerator parsing and conflict-aware registration`.

### Task 5: Hotkey wiring (plugin, file, tray fallback, bubble, settings)

**Files:**
- Create: `src-tauri/src/hotkeys.rs`, `src/settings/Hotkeys.svelte`
- Modify:
  - `src-tauri/Cargo.toml`
  - `src-tauri/src/lib.rs`, `ipc.rs`, `tray.rs`
  - `src/settings/App.svelte`
  - bindings

**Interfaces:**
- Consumes: Task 4 everything.
- Produces:
  - IPC `get_hotkeys() -> HotkeysView { bindings: BTreeMap<String,String>, status: BTreeMap<String,HotkeyStatus> }`.
  - IPC `set_hotkeys(bindings: BTreeMap<String,String>) -> HotkeysView`. It validates every value with `Accelerator::parse`, failing with code `validation` and field `<action>`. Then it writes the file atomically with the existing `write_atomic`, re-registers, and publishes `SettingChanged { key: "hotkeys" }`.
  - The file is `app_config_dir()/hotkeys_v2.json`.
  - Shared tray actions, extracted so hotkeys reuse them:
    - `toggle_overlays` (show/hide the overlay window)
    - `open_board` (the existing open)
    - `snooze_30` (the existing snooze path)

- [ ] **Step 1: Implement `GlobalShortcutRegistrar`**, which implements `Registrar` over `tauri_plugin_global_shortcut::GlobalShortcutExt`. Convert `Accelerator`'s `Display` string to `Shortcut` via `FromStr`. The handler maps the shortcut to an action and dispatches to the tray actions on `ShortcutState::Pressed` only.
- [ ] **Step 2: At setup, `load_config(file)` and then `register_all`.** For each `Conflict`:
  - Emit `CharacterEvent { character_id: None, state: "alert", text: "Shortcut <accel> dipakai aplikasi lain. Coba <fallback> di Settings → Hotkeys.", priority: 1 }`. The fallback part is omitted when it is `None`.
  - Add the tray item `hotkey_conflict` labelled "Hotkey conflict — open settings", which opens the main window. Rebuild the tray menu after `set_hotkeys`, so the item disappears once there are no conflicts.
- [ ] **Step 3: Hotkeys.svelte.**
  - One row per action: a text input, a status chip (Registered / Conflict / Invalid), and a "Use <fallback>" button when one is suggested.
  - Save calls `setHotkeys`.
  - Field errors come from `IpcError.field`.
- [ ] **Step 4: Run the gate, regenerate the bindings, and do a manual check.**
  - Run `npm run tauri dev`.
  - `Ctrl+Alt+D` hides and shows the overlay.
  - Bind a shortcut taken by another app, and confirm Conflict, the bubble and the tray item all appear.
- [ ] **Step 5: Commit** with message `feat(hotkeys): global shortcuts with tray fallback and settings tab`.

### Task 6: Social evaluator (core)

**Files:**
- Create: `crates/deskpal-core/src/social.rs`
- Modify: `crates/deskpal-core/src/lib.rs`

**Interfaces:**
- Produces, in `deskpal_core::social`:
  - `SocialPal { id: String, monitor_id: Option<String>, x: f64, y: f64, w: f64, h: f64 }` (the box in logical px).
  - `Interaction { a: String, b: String, line_a: String, line_b: String, started: DateTime<Utc>, duration_ms: u32 /* 6000 */ }`.
  - `SocialState::default()`.
  - `SocialState::evaluate(&mut self, pals: &[SocialPal], user_active: bool, now: DateTime<Utc>) -> Option<Interaction>`. It returns `Some` only when a new interaction starts.
  - `SocialState::note_reminder(&mut self, id: &str, now)`.
  - `SocialState::preempt(&mut self, id: &str, now) -> bool`. It returns true if an active interaction was cancelled.
  - `SocialState::active(&self, now) -> Option<&Interaction>`.
  - Constants: `MIN_GAP_PX = 60.0`, `MAX_GAP_PX = 600.0`, `COOLDOWN = 15 min`, `MAX_DURATION_MS = 6000`, `REMINDER_QUIET = 60 s`.
- **Distance rule:** the gap is the Euclidean distance between the two rectangles (0 if they overlap). It must satisfy `MIN_GAP_PX <= gap <= MAX_GAP_PX`. Both pals must have the same `monitor_id`. The pair key is sorted ids, and the cooldown applies per pair. At most one active interaction exists globally.
- Lines are picked deterministically by `(now.timestamp() as usize) % LINES.len()`, which keeps tests stable. There are at least 3 fixed Indonesian pairs.

- [ ] **Step 1: Write the failing tests** (the fake clock is plain `DateTime` values):
  - `starts_when_in_range`: gap 100 and user active give `Some`, with `duration_ms == 6000`.
  - `no_interaction_when_overlapping_or_other_monitor`: gap 0 gives `None`; different `monitor_id` gives `None`.
  - `no_interaction_when_too_far_or_user_idle`: gap 601 gives `None`; `user_active == false` gives `None`.
  - `tc_v2_int_02_cooldown_15min`: start at T, then `evaluate` at T+7s (ended) and T+14m59s gives `None`; at T+15m gives `Some`.
  - `tc_v2_int_05_preempted_by_work_event`: start at T. `preempt(a, T+2s)` returns `true`, and `active(T+2s)` is `None`. Because `preempt` also calls `note_reminder`, `evaluate(T+30s)` gives `None`, and at T+15m+1s it gives `Some`.
  - `recent_reminder_blocks`: `note_reminder(a, T)`, then `evaluate(T+59s)` gives `None`.
- [ ] **Step 2: Run** `cargo test -p deskpal-core social`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run the gate.** Expected: PASS.
- [ ] **Step 5: Commit** with message `feat(social): proximity interaction evaluator with cooldown and preemption`.

### Task 7: Social wiring (reminder loop + overlay)

**Files:**
- Modify:
  - `src-tauri/src/ipc.rs` (`HitRect` gains `id: String`)
  - `src-tauri/src/reminders.rs`
  - `src/overlay/main.ts` (send ids with the rects)
  - bindings

**Interfaces:**
- Consumes: Task 6 `SocialState`; `AppState.hit_regions`.
- Produces:
  - `CharacterEvent` for a social line: `state: "talk"`, `priority: 0`.
  - `line_b` is emitted 3 s after `line_a`. Use a `pending: Option<(Instant, CharacterEvent)>` in the loop; do not spawn a task.
  - The overlay has **no** priority handling today: `main.ts` just replaces the bubble. Add a per-pal `bubblePriority`. While `now < bubbleUntil`, drop any incoming event with a lower priority than the visible bubble.

- [ ] **Step 1: Write the failing test.** Add a pure `shouldShow(visiblePriority: number | null, visibleUntil: number, incoming: number, now: number): boolean` to `src/overlay/bubble.ts`. Test it with `low_priority_social_does_not_replace_alert` in `bubble.test.ts`:
  - visible priority 2 until 5000, incoming 0 at 1000: `false`
  - same, at 6000: `true`
  - incoming 3 at 1000: `true`
- [ ] **Step 2: Run** `npm test`. Expected: FAIL.
- [ ] **Step 3: Implement the loop.**
  - Each tick, after reminders, build `SocialPal`s from `hit_regions` joined with the DB `monitor_id` by `id`. Use `user_active = !idle`.
  - Every emitted reminder calls `social.note_reminder(id)` and `social.preempt(id)`.
  - A pending `line_b` is dropped if `b` was preempted.
- [ ] **Step 4: Run the gate, regenerate the bindings, and do a manual check.**
  - Create 2 characters about 200 px apart, and confirm the pair talks within a tick or two and not again for 15 min.
  - Add the debug shortcut env `DESKPAL_SOCIAL_COOLDOWN_SECS` only behind `cfg(debug_assertions)`, with a `shortcut:` comment.
- [ ] **Step 5: Commit** with message `feat(social): characters chat when nearby`.
