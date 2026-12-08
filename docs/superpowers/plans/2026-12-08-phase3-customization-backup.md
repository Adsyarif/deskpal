# DeskPal Phase 3 (v1.1 Customization & Backup) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Users can build custom roles and personas, snooze reminders for a set time, filter and export tasks, snap characters onto window tops, and safely export/import a full backup.

**Architecture:** Pure logic (rule parsing, template validation, snapping math, CSV/Markdown export) lives in `crates/deskpal-core` with unit tests. Backup lives in `crates/deskpal-storage/src/backup.rs`, so it can swap the database file under `Db`'s locks. `src-tauri` exposes thin IPC commands and the Windows window enumeration. Svelte pages call the generated `src/shared/bindings.ts`.

**Tech Stack:** Rust 2021 workspace, Tauri 2, rusqlite 0.43 (bundled, WAL), tauri-specta rc.29, Svelte 5 + Vite 8 + vitest 5. New crates: `zip` 2, `sha2` 0.10, `tauri-plugin-dialog` 2 (+ npm `@tauri-apps/plugin-dialog` 2).

**Spec:** `C:\Users\adris\.claude\plans\pasted-content-id-278f-kita-a-modular-teapot-of-442fe735-777c-4e94-b1e2-6d8bf0893edd.md` (section "Phase 3 — v1.1 Customization & Backup", plus "Scalability Foundations").

## Global Constraints

- Gate per task: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `npm run lint`, `npm test`. All must pass.
- Rust commands need `$env:Path = [Environment]::GetEnvironmentVariable('Path','User') + ';' + $env:Path` (toolchain is on D:).
- Write files with UTF-8 **without BOM**. A BOM in a JSON file breaks the `tauri-build` config parsing.
- IPC types must be specta-exportable. No `serde_json::Value` crosses IPC, because specta rejects BigInt. Use typed structs or `BTreeMap`s.
- Timestamps are RFC 3339 UTC with millis (`2026-01-31T08:00:00.000Z`). Use `deskpal_core::validation::now_utc()` and `normalize_utc()`.
- Migrations are append-only. `SUPPORTED_VERSION` stays 3. Phase 3 needs no new migration (`backup_history` already exists in 003). Migration 004 is reserved for Phase 4.
- Built-in rows (`is_custom = 0`) are read-only. Every custom-row mutation must touch only rows with `is_custom = 1`.
- Every mutating command publishes a `DomainEvent` on `state.bus`.
- After any IPC change, regenerate bindings with `cargo test -p deskpal-app export_typescript_bindings`, and commit `src/shared/bindings.ts`.
- Backup zip layout: `deskpal.db` + `backup_manifest.json` `{ "format": 1, "app_version": String, "schema_version": u32, "created_at": String, "db_sha256": hex String }`.
- Import order (spec): hash verify → anti-traversal (`enclosed_name`) → extract to sandbox → `PRAGMA integrity_check` → schema version check → close pool → snapshot to `recovery_last_good/` → overwrite → on error rollback → reopen pool. Log every outcome to `backup_history`.
- Snap threshold: 24 logical px.
- Shortcut comments use the form `// shortcut: <limit>, <when to upgrade>`.

## Review Focus

1. **Import of a zip whose DB has `user_version` 4 (from a newer app).** It must be rejected before touching live files. Pinned in Task 2 (`import_rejects_newer_schema`).
2. **A zip entry named `../evil.txt` or with an absolute path.** It must be rejected with nothing written outside the sandbox. Pinned in Task 2 (`import_rejects_traversal`).
3. **Deleting a custom persona or role still assigned to a character.** The user must get a `constraint` error, and the character must keep working. Pinned in Task 3 (`delete_custom_persona_in_use_fails`).
4. **CSV export of a title containing a comma, a quote or a newline.** The output must be RFC 4180-quoted so spreadsheets open it intact. Pinned in Task 5 (`csv_escapes_special_chars`).
5. **Snooze set, then the app restarts.** The snooze must survive the restart (it is a stored setting), and reminders must resume exactly at `snooze_until`. Pinned in Task 4 (`snooze_until_gates_reminders`).

## Rulings (decided while planning)

- **Per-notification sound:** deferred. Audio playback (rodio) does not exist yet, as Phase 2 shipped text-only. If wrong, the cost is a small follow-up task once audio lands.
- **Snap trigger shortcut:** replaced by snap-on-drop within 24 px, with **Alt held = no snap**. Global shortcuts are Phase 4 (`tauri-plugin-global-shortcut`). If wrong, Phase 4 adds the hotkey on top of the same `snap_position` command.
- **Characters stay put when the target window moves.** Following moving windows needs a hook loop. Recorded as a shortcut comment.
- **"Custom mute timer"** means snoozing reminders until a time, stored in setting `snooze_until`. `global_mute` remains audio-only.

## File Structure

| File | Responsibility |
|---|---|
| `crates/deskpal-storage/src/backup.rs` (new) | export/import zip, manifest, sandbox, snapshot/rollback, history log |
| `crates/deskpal-storage/src/db.rs` | add `path` field + `Db::swap_file` |
| `crates/deskpal-storage/tests/backup.rs` (new) | backup tests incl. TC-BK-02/05 |
| `crates/deskpal-core/src/rules.rs` (new) | parse/validate role rule JSON → `RoleSpec` |
| `crates/deskpal-core/src/persona.rs` (new) | typed persona templates + validation |
| `crates/deskpal-core/src/scheduler.rs` | `RoleSet` → `RoleSpec`, snooze gate |
| `crates/deskpal-core/src/export.rs` (new) | tasks → CSV / Markdown |
| `crates/deskpal-core/src/snap.rs` (new) | snap math |
| `crates/deskpal-storage/src/repo.rs` | custom role/persona CRUD, list_backup_history |
| `src-tauri/src/ipc.rs` | new commands |
| `src-tauri/src/winlist.rs` (new) | `EnumWindows` → visible top-level window rects |
| `src-tauri/src/tray.rs` | Snooze 30m/1h/2h items |
| `src/settings/Builders.svelte` (new) | role + persona builder UI |
| `src/settings/Backup.svelte` (new) | export/import UI |
| `src/board/App.svelte` | tags, tag filter, export button |
| `src/overlay/main.ts` | snap on drop |

---

### Task 1: Backup export

**Files:**
- Create: `crates/deskpal-storage/src/backup.rs`, `crates/deskpal-storage/tests/backup.rs`
- Modify: `crates/deskpal-storage/src/db.rs`, `crates/deskpal-storage/src/lib.rs` (`pub mod backup;`, new `StorageError::Backup(String)` and `Io(#[from] std::io::Error)` variants), `crates/deskpal-storage/Cargo.toml`, root `Cargo.toml` (workspace deps `zip = { version = "2", default-features = false, features = ["deflate"] }`, `sha2 = "0.10"`)

**Interfaces:**
- Produces: `pub struct BackupManifest { pub format: u32, pub app_version: String, pub schema_version: u32, pub created_at: String, pub db_sha256: String }` (serde).
- Produces: `pub fn export(db: &Db, dest_zip: &Path, app_version: &str) -> Result<BackupManifest>`
- Produces: `pub fn sha256_file(path: &Path) -> Result<String>` (lowercase hex).
- Produces: `Db::path(&self) -> &Path`. `Db` stores the path it was opened with.

- [ ] **Step 1: Write failing tests** in `tests/backup.rs`:
  - `export_writes_zip_with_manifest`: fresh Db + one task. Assert the zip has exactly the entries `deskpal.db` and `backup_manifest.json`, `manifest.schema_version == 3`, `manifest.format == 1`, and `db_sha256` equals `sha256_file` of the extracted `deskpal.db`.
  - `export_is_consistent_snapshot`: create a task and do not checkpoint. The extracted db opened with rusqlite has `COUNT(*) FROM sticky_note_tasks == 1` (proves WAL content is included).
  - `export_logs_history`: after export, `backup_history` has one row `kind='export', status='ok'`, `file_name` = dest file name, and `sha256` = the archive's sha256.
- [ ] **Step 2: Run** `cargo test -p deskpal-storage --test backup`. Expected: FAIL (module missing).
- [ ] **Step 3: Implement.** Steps:
  1. On the writer, run `PRAGMA wal_checkpoint(TRUNCATE)`, then `VACUUM INTO '<tempdir>/deskpal.db'`. The temp dir comes from `tempfile::tempdir_in(dest parent)`, so move `tempfile` from dev-deps to deps.
  2. Hash the db file, write the manifest JSON, and zip both entries with Deflated.
  3. Write to `dest.tmp`, then rename over `dest`.
  4. Insert the `backup_history` row. On any error, insert a `status='failed'` row with `error` set, then return the error.
- [ ] **Step 4: Run** `cargo test -p deskpal-storage`. Expected: all PASS.
- [ ] **Step 5: Commit** `feat(storage): backup export to zip with manifest and history`.

### Task 2: Backup import with rollback

**Files:**
- Modify: `crates/deskpal-storage/src/backup.rs`, `crates/deskpal-storage/src/db.rs`, `crates/deskpal-storage/tests/backup.rs`

**Interfaces:**
- Consumes: Task 1 `export`, `BackupManifest`, `sha256_file`, `Db::path`.
- Produces: `pub fn import(db: &Db, zip: &Path) -> Result<BackupManifest>`. It calls `import_with(db, zip, &|src, dst| std::fs::copy(src, dst).map(|_| ()))`.
- Produces: `pub fn import_with(db: &Db, zip: &Path, copy: &dyn Fn(&Path, &Path) -> std::io::Result<()>) -> Result<BackupManifest>` (the copy hook exists for fault injection).
- Produces: `Db::swap_file(&self, f: impl FnOnce(&Path) -> Result<()>) -> Result<()>`. It locks writer then reader, replaces both connections with `Connection::open_in_memory()` so the file handles close, runs `f(path)`, then reopens both via `open_connection` + `migrations::run`. If `f` fails, it still reopens, then returns `f`'s error.
- Rollback dir: `<db dir>/recovery_last_good/`. It holds a copy of `deskpal.db` (and `-wal`/`-shm` if present) taken before overwrite.

- [ ] **Step 1: Write failing tests:**
  - `import_roundtrip`: export with 1 task, create a 2nd task, import → `list_tasks().len() == 1`. Also assert `backup_history` has an `import`/`ok` row (after reopen).
  - `import_rejects_tampered_hash` (TC-BK-02): rewrite the zip with a modified `deskpal.db` but the original manifest. `import` returns `Err(StorageError::Backup(_))`, the live db sha256 is unchanged, and the history row is `failed`.
  - `import_rejects_traversal`: build a zip containing `../evil.txt` + valid entries. Error, and `tempdir/../evil.txt` does not exist.
  - `import_rejects_corrupt_db`: zip whose `deskpal.db` is 4096 random bytes, with a matching manifest hash. Error from the integrity/open stage, live db untouched.
  - `import_rejects_newer_schema`: export, then set `PRAGMA user_version = 4` on a copy, re-zip with the correct hash. The error mentions schema, live db untouched.
  - `import_write_failure_rolls_back` (TC-BK-05): `import_with` using a copy hook that returns `Err(io::Error::other("disk full"))` when `dst` is the live db path. After the call, the live `deskpal.db` bytes equal the pre-import bytes (compare `sha256_file` after `swap_file` reopen + checkpoint), `list_tasks` still works, and the history row is `rolled_back`.
- [ ] **Step 2: Run** `cargo test -p deskpal-storage --test backup`. Expected: the new tests FAIL.
- [ ] **Step 3: Implement**, in the spec's import order (Global Constraints):
  1. Unzip entries into a sandbox `tempdir`, using only `enclosed_name()`. Reject any entry where it is `None`, and reject any names other than the two expected.
  2. Hash-check the db against the manifest.
  3. Open the sandbox db read-only. `PRAGMA integrity_check` must return exactly `ok`. Check `user_version <= SUPPORTED_VERSION`.
  4. `db.swap_file(|path| { snapshot → copy(sandbox db, path) → remove stale -wal/-shm; on copy error restore snapshot with std::fs::copy })`.
  5. Write the history row after reopen.
  6. Older-schema backups are migrated by the reopen.
- [ ] **Step 4: Run** `cargo test -p deskpal-storage`. Expected: all PASS.
- [ ] **Step 5: Commit** `feat(storage): verified backup import with snapshot rollback`.

### Task 3: Custom roles & personas (core + storage + IPC)

**Files:**
- Create: `crates/deskpal-core/src/rules.rs`, `crates/deskpal-core/src/persona.rs`
- Modify: `crates/deskpal-core/src/scheduler.rs`, `crates/deskpal-core/src/lib.rs`, `crates/deskpal-core/src/events.rs` (add `RoleChanged { id }`, `PersonaChanged { id }`), `crates/deskpal-storage/src/repo.rs`, `crates/deskpal-storage/tests/storage.rs`, `src-tauri/src/ipc.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/reminders.rs`

**Interfaces:**
- Produces (core `rules.rs`):
  - `#[derive(Serialize, Deserialize, Type, Clone, PartialEq, Debug)] #[serde(tag = "type", rename_all = "snake_case")] pub enum Trigger { DailyAt { time: String }, TaskStart, TaskDueSoon { minutes_before: u32 }, TaskOverdue, WellbeingDue }`
  - `pub struct RoleRule { pub trigger: Trigger }` (serde ignores the existing `condition`/`action` keys on read).
  - `pub struct RoleSpec { pub daily_at: Option<NaiveTime>, pub task_start: bool, pub due_soon_minutes: Option<i64>, pub overdue: bool, pub wellbeing: bool }`, with `Default`.
  - `pub fn parse_rules(v: &serde_json::Value) -> Result<Vec<RoleRule>, ValidationError>`
  - `pub fn merge(rules: &[RoleRule]) -> RoleSpec`: the earliest `daily_at` wins, the largest `minutes_before` wins.
  - Validation: `minutes_before` 1..=240, `time` is `HH:MM`, 1..=10 rules.
- Changes (scheduler): `Context.roles: RoleSpec` replaces `RoleSet`. Delete `RoleSet`. `DUE_SOON_MINUTES` stays the default used by seeded rules (15). The daily prompt fires from `daily_at` until +3 h. Update the existing scheduler tests to build `RoleSpec` (the `ALL` const becomes a `RoleSpec` with `daily_at: Some(09:00)`, `due_soon_minutes: Some(15)`, and the rest `true`).
- Produces (core `persona.rs`):
  - `pub type PersonaTemplates = BTreeMap<String /*locale en|id*/, BTreeMap<String /*line key*/, Vec<String>>>`
  - `pub const LINE_KEYS: [&str; 8] = ["task_start","task_due_soon","task_overdue","drink","eat","rest","move","daily_planning_prompt"]`
  - `pub fn validate_templates(t: &PersonaTemplates) -> Result<(), ValidationError>`. Rules: locales ⊆ {en, id}; `en` must have all 8 keys; keys ⊆ LINE_KEYS; 1..=10 variants of 1..=200 chars each; the only `{…}` placeholders allowed are `{task}` and `{minutes_left}`.
- Produces (storage `repo.rs`):
  - `create_custom_role(conn, name, description, rules: &serde_json::Value) -> Result<Role>`, `update_custom_role(conn, id, name, description, rules)`, `delete_custom_role(conn, id)`
  - `create_custom_persona(conn, name, description, templates: &serde_json::Value) -> Result<Persona>`, `update_custom_persona(...)`, `delete_custom_persona(...)`
  - Each `UPDATE`/`DELETE` has `WHERE id = ?1 AND is_custom = 1`. Zero rows → `NotFound`. New ids are `role_custom_<uuid>` and `persona_custom_<uuid>`.
- Produces (IPC): `list_roles() -> Vec<RoleView { id, name, description, rules: Vec<RoleRule>, is_custom }>`, `save_role(id: Option<String>, input: RoleInput { name, description, rules: Vec<RoleRule> }) -> RoleView`, `delete_role(id)`, `get_persona(id) -> PersonaView { id, name, description, templates: PersonaTemplates, is_custom }`, `save_persona(id: Option<String>, input: PersonaInput { name, description, templates: PersonaTemplates }) -> PersonaView`, `delete_persona(id)`. Name 1..=60 chars, trimmed.
- `reminders.rs`: read roles each tick, build a `HashMap<id, RoleSpec>` from `parse_rules` (log and skip invalid ones), and merge the specs of each character's `role_ids`.

- [ ] **Step 1: Write failing tests:**
  - core `rules.rs`: `parses_seeded_rules` (paste the three seeded JSON arrays from `002_seed_defaults.sql`; the merged spec of all three equals `daily_at 09:00, task_start, due_soon 15, overdue, wellbeing`); `rejects_bad_rules` (`minutes_before: 0` → Err field `rules`; `time: "25:00"` → Err; 11 rules → Err; unknown `type` → Err).
  - core `persona.rs`: `accepts_seeded_templates` (deserialize the cheerful persona JSON from 002 into `PersonaTemplates` → Ok); `rejects_bad_templates` (missing `en.drink`, `fr` locale, `{name}` placeholder, 201-char line, 0 variants → each Err).
  - core `scheduler.rs`: `custom_due_soon_window` (RoleSpec with `due_soon_minutes: Some(60)`, deadline 45 min ahead → `task_due_soon`; with `Some(15)` → None).
  - storage: `custom_role_crud_and_builtin_protected` (create → listed with `is_custom`; update builtin `role_admin` → NotFound; delete custom → gone); `delete_custom_persona_in_use_fails` (assign the custom persona to a character → delete returns `Sqlite` ConstraintViolation, persona still listed).
- [ ] **Step 2: Run** `cargo test --workspace`. Expected: new tests FAIL (compile errors count).
- [ ] **Step 3: Implement** as specified in Interfaces. Register the 6 new commands in `specta_builder()`. Remove `list_personas`' `PersonaSummary` only if unused; keep it, because onboarding uses it.
- [ ] **Step 4: Run** the full gate (Global Constraints) + regenerate bindings. Expected: PASS.
- [ ] **Step 5: Commit** `feat: custom roles and personas with validated rule/template schemas`.

### Task 4: Reminder snooze timer

**Files:**
- Modify: `crates/deskpal-core/src/models.rs` (`Settings.snooze_until: Option<String>`; `SettingsPatch` fields below), `crates/deskpal-core/src/validation.rs`, `crates/deskpal-core/src/scheduler.rs`, `src-tauri/src/reminders.rs`, `src-tauri/src/tray.rs`, `src/settings/App.svelte`

**Interfaces:**
- `SettingsPatch` gains `snooze_until: Option<String>` (normalized via `normalize_utc`, must be in the future and ≤ 24 h ahead) and `clear_snooze: Option<bool>` (true → stores JSON `null`).
- `Context` gains `snooze_until: Option<DateTime<Utc>>`. `tick` returns `None` while `now < snooze_until`. Wellbeing baselines still update.
- Tray: submenu "Snooze reminders" with items `snooze_30`, `snooze_60`, `snooze_120`, `snooze_off`.

- [ ] **Step 1: Write failing tests:** scheduler `snooze_until_gates_reminders` (overdue task; `snooze_until = now+10m` → None; at `now+10m` → `task_overdue`); validation `snooze_must_be_future_and_within_24h` (past → Err field `snooze_until`; +25 h → Err; +1 h → Ok); models `settings_from_map_reads_null_snooze` (`snooze_until: null` → `None`).
- [ ] **Step 2: Run** `cargo test -p deskpal-core`. Expected: FAIL.
- [ ] **Step 3: Implement.** Settings page: show "Snoozed until HH:MM" + a Resume button (`setSettings({ clear_snooze: true })`).
- [ ] **Step 4: Run** the full gate. Expected: PASS.
- [ ] **Step 5: Commit** `feat: snooze reminders for a set time from tray or settings`.

### Task 5: Tags, tag filter, CSV/Markdown export

**Files:**
- Create: `crates/deskpal-core/src/export.rs`
- Modify: `crates/deskpal-core/src/lib.rs`, `src-tauri/src/ipc.rs`, `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml` + `src-tauri/capabilities/main.json` (add `tauri-plugin-dialog`, permission `dialog:default`), `package.json` (`@tauri-apps/plugin-dialog`), `src/board/App.svelte`

**Interfaces:**
- Produces: `pub fn to_csv(tasks: &[Task]) -> String`. Header `title,status,deadline,tags,body`. Tags are joined with `;`. RFC 4180 quoting: a field containing `,` `"` `\n` or `\r` is wrapped in quotes with `"` doubled. Line ending `\r\n`.
- Produces: `pub fn to_markdown(tasks: &[Task]) -> String`. Format: `# DeskPal tasks`, then sections `## Open` and `## Done`, each line `- [ ] Title — due 2026-03-02 10:00 UTC #tag1 #tag2` (`- [x]` for done; omit the due part if there is no deadline).
- IPC: `export_tasks(path: String, format: ExportFormat /* "csv" | "markdown" */, tag: Option<String>) -> u32` (count written). Filters to tasks containing `tag` when set. Writes atomically (tmp + rename).
- Board: a tag input on each card (comma-separated, saved through `updateTask` with `tags`), a tag `<select>` filter in the header (built from all tags), and an Export button. The button calls the dialog `save({ filters: [{ name: "CSV", extensions: ["csv"] }, { name: "Markdown", extensions: ["md"] }] })`, picks the format from the extension, and calls `exportTasks`.

- [ ] **Step 1: Write failing tests:** `csv_escapes_special_chars` (title `a,"b"\nc` → field `"a,""b""\nc"`; header exact; 2 tasks → 3 lines); `markdown_groups_by_status` (exact expected string for 1 open with deadline + tags and 1 done without deadline).
- [ ] **Step 2: Run** `cargo test -p deskpal-core export`. Expected: FAIL.
- [ ] **Step 3: Implement** core, then IPC, then plugin registration (`.plugin(tauri_plugin_dialog::init())`), then the board UI.
- [ ] **Step 4: Run** the full gate. Expected: PASS.
- [ ] **Step 5: Commit** `feat(board): tags, tag filter and CSV/Markdown export`.

### Task 6: Snap characters onto window tops

**Files:**
- Create: `crates/deskpal-core/src/snap.rs`, `src-tauri/src/winlist.rs`
- Modify: `crates/deskpal-core/src/lib.rs`, `src-tauri/src/ipc.rs`, `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml` (windows-sys features `Win32_Foundation`, `Win32_UI_WindowsAndMessaging`, `Win32_Graphics_Dwm`), `src/overlay/main.ts`

**Interfaces:**
- Produces (core): `#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Type)] pub struct Rect { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }`; `pub const SNAP_THRESHOLD: f64 = 24.0;` `pub fn snap(char_box: Rect, windows: &[Rect], screen: Rect) -> Option<(f64, f64)>`.
  - Candidate edges are each window's top edge (`y = win.y`) where the character's horizontal center lies within `[win.x, win.x + win.w]`, plus the screen bottom (`screen.y + screen.h`).
  - Pick the edge nearest to the character's feet (`char_box.y + char_box.h`) within the threshold.
  - Return `(char_box.x, edge - char_box.h)`. None if no edge is within the threshold.
- Produces (app): `winlist::visible_windows(exclude: isize /*overlay HWND*/) -> Vec<Rect>` in physical px. It keeps visible, non-minimized, non-cloaked (`DwmGetWindowAttribute DWMWA_CLOAKED`) windows with a non-empty title, in z-order. Off Windows: return empty.
- IPC: `snap_position(rect: Rect) -> Option<(f64, f64)>`. Takes and returns overlay-relative logical px. It converts window rects using the overlay's outer position and scale factor.
- Overlay: on drag end, if `!e.altKey`, call `snapPosition`. If Some, move the character there (with a 120 ms CSS transition) before saving.

- [ ] **Step 1: Write failing tests** (core): `snaps_to_window_top_within_threshold` (char at feet y=490, window top 500, center inside → Some((x, 500 - h))); `ignores_window_when_center_outside` (→ None); `prefers_nearest_edge` (two windows at 495 and 510 → 495); `snaps_to_screen_bottom` (feet 1020, screen bottom 1032 → Some).
- [ ] **Step 2: Run** `cargo test -p deskpal-core snap`. Expected: FAIL.
- [ ] **Step 3: Implement** core, then `winlist.rs` (add `// shortcut: snapped characters don't follow moving windows, add a WinEvent hook when users ask`), then IPC, then overlay.
- [ ] **Step 4: Run** the full gate. Expected: PASS.
- [ ] **Step 5: Commit** `feat(overlay): snap characters onto window tops on drop`.

### Task 7: Builder & backup UI (settings)

**Files:**
- Create: `src/settings/Builders.svelte`, `src/settings/Backup.svelte`, `src/settings/templates.ts`, `src/settings/templates.test.ts`
- Modify: `src/settings/App.svelte` (tabs: General · Roles & Personas · Backup), `src-tauri/src/ipc.rs` + `src-tauri/src/lib.rs` (`export_backup(path) -> BackupInfo { created_at, db_sha256 }`, `import_backup(path) -> BackupInfo`, `list_backup_history() -> Vec<BackupHistoryRow { kind, file_name, status, error, created_at }>`; repo fn `list_backup_history(conn, limit: u32)` newest first; after import publish `SettingChanged { key: "*" }` and `CharacterUpdated { id: "*" }` so windows reload)

**Interfaces:**
- Consumes: Task 1/2 `backup::export(db, path, env!("CARGO_PKG_VERSION"))` / `backup::import`; Task 3 role/persona commands; Task 5 dialog plugin.
- Produces (`templates.ts`): `linesToVariants(text: string): string[]` (split on newlines, trim, drop empties) and `variantsToLines(v: string[]): string`.
- Role builder: list roles (built-ins marked read-only). The form has a name, a description, and a rule list. Each rule is a trigger-type select plus a time input for `daily_at` and a minutes input for `task_due_soon`. Buttons: Save / Delete.
- Persona builder: name, description, a locale tab (en/id), and per line key a textarea (one variant per line). "Duplicate" on a built-in prefills a new custom persona.
- Backup tab: Export → dialog `save` (default name `deskpal-backup-YYYYMMDD-HHMM.zip`); Import → dialog `open` + a confirm text "This replaces all current data. Continue?"; history table.
- Errors are shown with `describeError` (field name included).

- [ ] **Step 1: Write failing test** `templates.test.ts`: `linesToVariants("  a \n\n b\n")` → `["a","b"]`; round-trip `variantsToLines(["a","b"])` → `"a\nb"`.
- [ ] **Step 2: Run** `npm test`. Expected: FAIL.
- [ ] **Step 3: Implement** the commands, regenerate bindings, then build the UI.
- [ ] **Step 4: Run** the full gate + `npm run build`. Expected: PASS. Manual: `npm run tauri dev`, create a custom role with `task_due_soon 60`, assign it via onboarding, export a backup, add a task, import → the task is gone.
- [ ] **Step 5: Commit** `feat(settings): role/persona builders and backup UI`.
