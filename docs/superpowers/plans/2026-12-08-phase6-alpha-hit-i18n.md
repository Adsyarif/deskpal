# DeskPal Phase 6 (Alpha hit-testing + i18n) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:**
- Clicks pass through the transparent parts of a character's box, not only the area outside the box.
- Every user-facing string can be shown in English or Indonesian. That covers the UI pages, the tray menu and the system bubbles.

**Architecture:**
- **Alpha mask.** Once per pal load, the overlay computes a coarse alpha grid from the sprite sheet: the union of every frame, downsampled. It sends the grid along with the hit rect. The Rust 30 Hz hit-test then checks the rect and the grid cell.
- **i18n on the frontend.** Strings live in a typed dictionary module `src/shared/i18n.ts`, read through `t()`.
- **i18n in Rust.** Rust-side strings (tray labels, the hotkey-conflict bubble, social lines) live in `deskpal_core::i18n`.
- **Locale.** The existing `Settings.locale` (`en` | `id`) drives both.

**Tech Stack:** Rust, Tauri 2, Svelte 5, TypeScript, vitest. No new dependencies.

**Spec:** `C:\Users\adris\.claude\plans\pasted-content-id-278f-kita-a-modular-teapot-of-442fe735-777c-4e94-b1e2-6d8bf0893edd.md`. The relevant parts:
- "Hit-testing by alpha mask (sprite: per-frame alpha …) instead of rectangle — wide animals or odd shapes stay click-through around the body."
- "i18n keys for UI and persona templates (locale-aware)."

## Global Constraints

- Gate: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `npx svelte-check --tsconfig ./tsconfig.json --fail-on-warnings` (0/0), `npm test`.
- Cargo env: `$env:Path = [Environment]::GetEnvironmentVariable('Path','User') + ';' + $env:Path`.
- After an IPC change, regenerate bindings with `cargo test -p deskpal-app export_typescript_bindings`. Never hand-edit `src/shared/bindings.ts`.
- No `serde_json::Value` crosses IPC.
- Write UTF-8 without BOM.
- Shortcut comments use the form `// shortcut: <limit>, <when to upgrade>`.
- Hit mask grid size: **32×32 cells per character box**, stored as a `Vec<u8>` of 0/1 values in row-major order. A cell is opaque if any pixel in it, in any frame, has alpha **≥ 16**.
- The hit-test must stay at ~30 Hz and allocate nothing per tick.
- Locales: `en` and `id`. An unknown key, or a key missing in `id`, falls back to `en`, and if that is also missing, to the key itself. Lookups never throw or panic.
- The en and id dictionaries must have identical key sets. A test enforces this.

## Rulings (decided while planning)

- **The mask is the union of all frames**, not per frame. Per-frame masks would need a mask update at fps rate over IPC. A union is a superset of the body, so clicks never miss the character. If wrong, the cost is a slightly larger click area on animated limbs.
- **SVG sheets get an all-opaque mask.** `pal_classic` is SVG, and canvas `getImageData` on an SVG image works on same-origin, so compute it anyway. On any failure (for example a tainted canvas), fall back to `mask: null`, which means a full rect.
- **The default locale stays `en`.** The Settings page gets a Language select. There is no OS locale detection, because Tauri has no stable cross-platform API for it without another plugin.
- **Persona templates are untouched.** They are already locale-aware via `render_line`.

## Review Focus

1. **The pack sheet fails to decode, or the canvas is tainted.** The mask must be `null` and the hit area the full rect. The character must stay clickable. Pinned in Task 1 (`mask_null_means_full_rect` in Rust, `computeAlphaMask returns null on error` in vitest).
2. **A character is scaled (scale ≠ 1).** The grid maps by fraction of the box, not by pixels, so scale does not matter. Pinned in Task 1 (`hit_uses_fraction_of_box`).
3. **The cursor sits exactly on the right or bottom edge.** The cell index must clamp to `cols-1` / `rows-1`, with no out-of-bounds panic. Pinned in Task 1 (`edge_cell_clamped`).
4. **The locale is switched while windows are open.** Every open page re-renders in the new language without a reload. The tray menu rebuilds. Pinned in Task 3 (manual) and Task 2 (`tray labels follow locale` unit test on the label function).
5. **A malformed mask arrives from the frontend** (wrong length, for example). It is treated as no mask, never indexed out of bounds. Pinned in Task 1 (`bad_mask_len_treated_as_full_rect`).

---

### Task 1: Alpha-mask hit-testing

**Files:**
- Modify:
  - `src-tauri/src/ipc.rs`: `HitRect` gains `mask: Option<HitMask>`, where `HitMask { cols: u32, rows: u32, cells: Vec<u8> }`.
  - `src-tauri/src/windows.rs`: `spawn_hit_test` uses `hit()`.
  - `src/overlay/main.ts`, `src/overlay/renderer.ts`.
  - `src/shared/bindings.ts` (regenerated).
- Create: `src/overlay/mask.ts`, `src/overlay/mask.test.ts`.

**Interfaces:**
- Produces, in Rust:
  - `pub fn hit(r: &HitRect, x: f64, y: f64) -> bool` (in `ipc.rs` or a small `hit.rs`):
    - If the point is outside the rect, return false.
    - If `mask` is None, or `cells.len() != cols*rows`, or cols/rows is 0, return true.
    - Otherwise: `cx = min(((x-r.x)/r.w*cols) as usize, cols-1)`, the same for `cy`, then return `cells[cy*cols+cx] != 0`.
- Produces, in TS:
  - `computeAlphaMask(data: Uint8ClampedArray, sheetW: number, frameW: number, frameH: number, frames: Array<{col:number,row:number}>, grid = 32, threshold = 16): Uint8Array`. This is pure: union over frames.
  - `maskForPack(img: HTMLImageElement, manifest: PackManifest): HitMask | null`. It draws the sheet on an `OffscreenCanvas`/canvas, calls `getImageData`, then `computeAlphaMask`. It returns `null` on any exception.
- Each `Pal` stores its `mask` (computed once in `createPal`), and `reportHitRegions` sends it. The drag rect sends `mask: null`.

- [ ] **Step 1: Write the failing tests.**
  - Rust (`#[cfg(test)]` next to `hit`):
    - `mask_null_means_full_rect`
    - `hit_uses_fraction_of_box`. The rect is (10,10,200,100) and the mask is 2×1 with `[0,1]`. Point (50,50) gives false. Point (150,50) gives true.
    - `edge_cell_clamped`. The point is (r.x+r.w-0.0001, r.y+r.h-0.0001), with no panic.
    - `bad_mask_len_treated_as_full_rect`
    - `outside_rect_false`
  - vitest `mask.test.ts`:
    - A 4×4-pixel sheet with 2 frames of 2×2 each. Frame 0 has an opaque pixel at (0,0) and frame 1 has one at (1,1). With grid 2, the result is `[1,0,0,1]` (the union).
    - An alpha of 15 counts as transparent.
    - `maskForPack` with an image whose `getContext` throws returns `null`.
- [ ] **Step 2: Run** `cargo test -p deskpal-app hit` and `npm test`. Expected: FAIL.
- [ ] **Step 3: Implement.** In `windows.rs`, replace the inline rect check with `.any(|r| hit(r, x, y))`. Remove the `// shortcut: rectangular hit boxes` comment in `main.ts`.
- [ ] **Step 4: Run the gate.** Regenerate bindings. Expected: PASS.
- [ ] **Step 5: Commit** with message `feat(overlay): alpha-mask hit testing`.

### Task 2: i18n core (dictionaries, Rust strings, language setting)

**Files:**
- Create:
  - `src/shared/i18n.ts`, `src/shared/i18n.test.ts`.
  - `crates/deskpal-core/src/i18n.rs`.
- Modify:
  - `crates/deskpal-core/src/lib.rs`.
  - `src-tauri/src/tray.rs`: labels via `i18n::text`. The menu rebuilds on `SettingChanged` for `locale` or `*`.
  - `src-tauri/src/hotkeys.rs`: the conflict bubble text via `i18n`.
  - `crates/deskpal-core/src/social.rs`: line pairs per locale. `evaluate` gains `locale: &str`, or lines are chosen by the caller. Pick one, keep the tests green, and update `reminders.rs` to match.
  - `src/settings/App.svelte`: a Language select (English / Bahasa Indonesia) using `setSetting({ locale })`.

**Interfaces:**
- Produces, in TS:
  - `type Locale = "en" | "id"`.
  - `const dict: Record<Locale, Record<Key, string>>`, where `Key` is the key union of `en` (`as const` object).
  - `t(locale: Locale, key: Key, vars?: Record<string, string | number>): string`. Interpolation is `{name}`. Fallback order: `id`, then `en`, then the key.
  - `createLocale()`: a Svelte-5-compatible helper that loads `settings.locale` once and updates on `events.domainEventMsg` `SettingChanged` with key `locale` or `*`. It returns `{ get current(): Locale }`. Put the rune-based helper in `src/shared/locale.svelte.ts` if runes require a `.svelte.ts` file.
- Produces, in Rust (`deskpal_core::i18n`):
  - `pub fn text(locale: Locale, key: &str) -> &'static str`, using a `match` table with `en` fallback, then a `"?"` + key log fallback. The return value must never panic.
  - `pub fn fill(template: &str, vars: &[(&str, &str)]) -> String`.
  - Keys:
    - Tray: `tray.open_settings`, `tray.open_board`, `tray.show_hide`, `tray.mute`, `tray.pause`, `tray.snooze`, `tray.snooze_30`, `tray.snooze_60`, `tray.snooze_120`, `tray.snooze_off`, `tray.hotkey_conflict`, `tray.quit`. Grep `tray.rs` for every existing label.
    - Hotkeys: `hotkey.conflict` (`Shortcut {accel} …`) and `hotkey.conflict_fallback`.
  - Social lines are a per-locale `&[(&str,&str)]`.
- Indonesian copy: keep the existing Indonesian text verbatim where it already exists.

- [ ] **Step 1: Write the failing tests.**
  - vitest:
    - `en and id have identical keys`.
    - `t falls back to en then key`. Cast an unknown key to test this.
    - `t interpolates vars`.
  - Rust:
    - `every_key_has_en_and_id`. Iterate a `KEYS` const and assert both locales return something other than the fallback.
    - `unknown_key_does_not_panic`.
    - `fill_replaces_vars`.
    - `social_lines_per_locale`.
    - `tray_labels_follow_locale`. Extract a pure `fn tray_labels(locale) -> Vec<(&str /*id*/, &str /*label*/)>` in `tray.rs`.
- [ ] **Step 2: Run** the tests. Expected: FAIL.
- [ ] **Step 3: Implement.** For now, the dictionary needs only the keys that Task 2 itself uses plus the Language select label. Task 3 adds the page keys.
- [ ] **Step 4: Run the gate.** Expected: PASS.
- [ ] **Step 5: Commit** with message `feat(i18n): locale dictionaries, localized tray and system bubbles`.

### Task 3: Translate every page

**Files:**
- Modify:
  - `src/settings/App.svelte`, `Backup.svelte`, `Builders.svelte`, `Hotkeys.svelte`, `Packs.svelte`.
  - `src/board/App.svelte`, `src/onboarding/App.svelte`.
  - `src/shared/i18n.ts`, which gains all page keys.
  - `src/shared/errors.ts`, only if it holds user-facing copy.

**Interfaces:**
- Consumes: Task 2 `t`, `createLocale`.

- [ ] **Step 1: Inventory.** Extract every user-visible literal: labels, buttons, headings, placeholders, `title=` attributes, confirm/alert text and status messages. Each becomes a key named `<page>.<thing>`, for example `board.add_task` or `packs.import`. Technical identifiers in code tags stay untouched: ids, enum values, file names.
- [ ] **Step 2: Write the Indonesian copy** for every key. Keep it short and natural, with no machine-literal phrasing.
- [ ] **Step 3: Replace the literals** with `t(loc.current, "key")`. The existing parity test from Task 2 now covers the new keys.
- [ ] **Step 4: Run the gate.** `svelte-check` must stay 0/0. Then check by hand:
  - Run `npm run tauri dev`.
  - Switch Language to Bahasa Indonesia.
  - Settings, board and onboarding switch without a reload, and so does the tray menu.
  - Switch back to English.
- [ ] **Step 5: Commit** with message `feat(i18n): translate settings, board and onboarding`.
