# Phase 7: 3D Character Renderer (glTF + VRM) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Character packs can ship a `.glb` (any shape, animation clips by name) or `.vrm` (humanoid, expressions) model. These packs render on the overlay through the same 7-state machine, hit mask and bubble logic as sprite packs.

**Architecture:**
- The Rust manifest gains an optional `model` block, and `sprite` becomes optional. Validation branches on `renderer`.
- A pure `glb_info` probe checks the binary header and the budget.
- The importer accepts `.glb` and `.vrm` and checks them in place of the PNG.
- On the frontend, `createRenderer` lazy-imports `renderer3d.ts` (three.js, plus `@pixiv/three-vrm` for VRM only), so sprite-only overlays never load three.
- 3D hit masks are read back from the WebGL canvas and refreshed periodically.

**Tech Stack:** Rust (serde_json), three.js, @pixiv/three-vrm, Svelte 5/TS, vitest.

**Spec:** master plan `C:\Users\adris\.claude\plans\pasted-content-id-278f-kita-a-modular-teapot-of-442fe735-777c-4e94-b1e2-6d8bf0893edd.md`, section "Character Model — any shape". Port reference: `legacy-electron/src/renderer/vrmAvatar.js` (read only, never modify).

## Global Constraints

- `renderer` must be one of `"sprite" | "gltf" | "vrm"`. Any other value is rejected (`field: "renderer"`).
- `sprite` is required when `renderer == "sprite"`. `model` is required when `renderer` is `gltf` or `vrm`. The block for the other renderer must be absent.
- `model.file` is a plain file name ending in `.glb` (gltf) or `.vrm` (vrm). `model.width` and `model.height` are in `16..=1024` (CSS px at scale 1).
- The model file must be a GLB v2 container: magic `glTF`, version `2`, header length == file size, first chunk `JSON`.
- The model file must not reference external URIs: every `buffers[].uri` and `images[].uri` must be absent or start with `data:`.
- Model budget: summed `accessors[i].count` over every `POSITION` attribute ≤ `150_000` vertices, `images.len()` ≤ `16`, file ≤ the existing `MAX_FILE_BYTES` (20 MiB).
- For 3D packs, each `states.<s>` has `loop`, optional `duration_ms`, and optional `clip` (animation name, 1..=64 chars). `row/frames/fps` are sprite-only and default to 0 when absent.
- Missing states keep the existing fill rule: `fallback_state`, then `idle`. A state whose `clip` is missing from the file plays the idle clip, or a static pose if there is no idle clip.
- `three` and `@pixiv/three-vrm` are loaded only via dynamic `import()` from `createRenderer`. `npm run build` must emit them in a separate chunk, never in the overlay entry chunk.
- Any 3D load failure falls back to the built-in sprite pack (the existing `createPal` catch). The overlay must never be left empty.
- CSP `img-src` gains `blob:`, because GLB textures decode through blob URLs. Nothing else in the CSP changes.
- Files are UTF-8 without BOM. Shortcut comments use the form `// shortcut: <limit>, <when to upgrade>`. Migrations are untouched: `character_packs.renderer` already stores the string.

## Review Focus

1. **A GLB whose JSON chunk length overruns the file**, or a truncated file. `glb_info` must return `None`, never panic or slice out of bounds. Test: `glb_info_rejects_truncated_and_overrun` (Task 1).
2. **A `.vrm` pack whose model is a plain glTF without VRM extension.** The overlay must fall back to the built-in sprite, not show a blank or broken canvas. Test: `createRenderer` rejects when `userData.vrm` is missing (Task 4, `vrmOrThrow` unit test).
3. **A sprite pack manifest from Phase 4 (no `model`, states with row/frames/fps)** must still validate byte-identically. Test: the existing pack tests stay green, plus `sprite_manifest_still_valid_without_model` (Task 1).
4. **A 3D pack zip containing a stray `.png`.** It is allowed (thumbnails) and ignored. A 3D zip missing its model file is rejected with "missing (names are case-sensitive)". Test: `import_gltf_missing_model_rejected` (Task 2).
5. **The hit mask of a 3D character that moves outside its first-frame silhouette** must refresh without spamming IPC. `setHitRegions` is called only when the mask changes. Test: `masksEqual` unit test (Task 3).

---

### Task 1: Manifest schema + GLB probe (core)

**Files:**
- Modify: `crates/deskpal-core/src/pack.rs`

**Interfaces:**
- Produces:
  - `pub struct ModelSpec { pub file: String, pub width: u32, pub height: u32 }`
  - `PackManifest.sprite: Option<SpriteSpec>` and `PackManifest.model: Option<ModelSpec>`, both `#[serde(default, skip_serializing_if = "Option::is_none")]`
  - `StateSpec.row/frames/fps` get `#[serde(default)]`. `StateSpec.clip: Option<String>` gets `#[serde(default, skip_serializing_if = "Option::is_none")]`.
  - `pub struct GlbInfo { pub vertices: u64, pub images: usize }`
  - `pub fn glb_info(bytes: &[u8]) -> Option<GlbInfo>`. It returns `None` when the header is wrong, the chunk overruns, the JSON is bad, or any external URI is present.
  - `pub const MAX_MODEL_VERTICES: u64 = 150_000; pub const MAX_MODEL_IMAGES: usize = 16;`
  - `PackManifest::rows()` returns 0 when `sprite` is `None`.

- [ ] **Step 1: Write failing tests** in the existing `#[cfg(test)]` module:
  - `renderer_must_be_known`: `"renderer":"live2d"` gives `Err` with field `"renderer"`.
  - `gltf_manifest_requires_model`: renderer `gltf` with no `model` gives `Err` field `"model"`. Renderer `gltf` with a `sprite` block gives `Err` field `"sprite"`.
  - `model_file_extension_matches_renderer`: gltf + `"a.vrm"` gives `Err` field `"model.file"`. vrm + `"a.vrm"` gives `Ok`.
  - `model_size_in_range`: width 15 gives `Err` field `"model.width"`.
  - `three_d_states_accept_clip_without_row`: `{"idle":{"loop":true,"clip":"Idle"}}` validates. A clip longer than 64 chars gives `Err` field `"states.idle.clip"`.
  - `sprite_manifest_still_valid_without_model`: the existing sprite fixture validates. Re-serializing it emits no `model` key and no `clip` key.
  - `glb_info_reads_counts`: a hand-built GLB (helper `fn glb(json: &str) -> Vec<u8>`: 12-byte header + JSON chunk padded to 4 with spaces) whose JSON has two meshes with POSITION accessors of count 10 and 20, plus one image, gives `GlbInfo{vertices:30, images:1}`.
  - `glb_info_rejects_truncated_and_overrun`: `None` for fewer than 20 bytes, wrong magic, version 1, header length != len, and a chunk length past the end.
  - `glb_info_rejects_external_uri`: `buffers[0].uri = "model.bin"` gives `None`. `images[0].uri = "data:image/png;base64,AA=="` gives `Some`.

- [ ] **Step 2: Run** `cargo test -p deskpal-core pack`. Expected: the new tests fail.

- [ ] **Step 3: Implement.**
  - In `validate_manifest`:
    - Check `renderer` against the three values.
    - Validate `sprite` (existing checks, including the sheet ≤ 4096 check and the per-state row/frames/fps range checks) only for `sprite`.
    - Validate `model` only for `gltf`/`vrm`.
    - Check `clip` length `1..=64` whenever present.
  - `glb_info`:
    - Read the little-endian u32s at 0/4/8 and the chunk header at 12/16.
    - `serde_json::from_slice` the JSON chunk into `serde_json::Value`. This is core-internal only and never crosses IPC.
    - Count vertices by walking `meshes[].primitives[].attributes.POSITION` and summing `accessors[idx].count`.
    - Use checked arithmetic; overflow gives `None`.

- [ ] **Step 4: Run** `cargo test -p deskpal-core`. Expected: all pass.

- [ ] **Step 5: Commit** `feat(pack): manifest model block and GLB probe`.

### Task 2: Importer + pack protocol accept models

**Files:**
- Modify: `crates/deskpal-storage/src/packs.rs`, `src-tauri/src/packs_protocol.rs`, `src-tauri/tauri.conf.json` (CSP)

**Interfaces:**
- Consumes: `glb_info`, `MAX_MODEL_VERTICES`, `MAX_MODEL_IMAGES`, `ModelSpec`, `Option<SpriteSpec>` (Task 1).
- Produces: `ImportReport.pack.renderer` is `"gltf"` or `"vrm"` for model packs. The protocol serves `.glb`/`.vrm` as `model/gltf-binary`.

- [ ] **Step 1: Write failing tests** next to the existing importer tests. Reuse their zip-building helper, and build GLB bytes with a local copy of Task 1's helper.
  - `import_gltf_pack_ok`: manifest renderer gltf + `buddy.glb` (30 vertices) gives `Ok`, the row renderer is `"gltf"`, and the file is present in `packs/<id>/`.
  - `import_gltf_missing_model_rejected`: the error message contains `"missing (names are case-sensitive)"`.
  - `import_model_over_budget_rejected`: POSITION count 150_001 gives an error whose message contains `"150000"`.
  - `import_model_not_glb_rejected`: PNG bytes named `x.glb` give an error containing `"not a GLB"`.
  - `import_gltf_with_png_thumbnail_ok`: an extra `thumb.png` is accepted.
  - In `packs_protocol.rs` tests: `resolve` of `/<id>/m.vrm` gives mime `model/gltf-binary`.

- [ ] **Step 2: Run** `cargo test -p deskpal-storage packs` and `cargo test -p deskpal-app packs_protocol`. Expected: they fail.

- [ ] **Step 3: Implement.**
  - `entry_name` allows `.glb` and `.vrm`.
  - Stage 4 branches:
    - `sprite`: the existing PNG check.
    - `gltf`/`vrm`: read the model (same `names.contains` case-sensitive lookup), then run `glb_info`.
      - `None` gives `"<file> is not a GLB v2 file"`.
      - Over budget gives `"<file> has N vertices (max 150000)"` or `"<file> has N images (max 16)"`.
  - Protocol mime: `.glb`/`.vrm` map to `model/gltf-binary`.
  - CSP: change `img-src 'self' asset: data: http://pack.localhost` to `img-src 'self' asset: data: blob: http://pack.localhost`.

- [ ] **Step 4: Run** `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`. Expected: green.

- [ ] **Step 5: Commit** `feat(packs): import glTF/VRM model packs`.

### Task 3: GltfRenderer, lazy loading, 3D hit mask, sample pack

**Files:**
- Modify: `package.json` (add deps `three`, `@types/three` dev, `@pixiv/three-vrm`), `src/overlay/renderer.ts`, `src/overlay/main.ts`, `src/overlay/mask.ts`
- Create: `src/overlay/renderer3d.ts`, `src/overlay/renderer3d.test.ts`, `scripts/gen-sample-3d-pack.mjs`
- Test: `src/overlay/mask.test.ts`

**Interfaces:**
- Consumes: the manifest shape from Task 1 (TS mirror). Served URL `base + model.file` (Task 2).
- Produces:
  - TS `PackManifest` gains `model?: { file: string; width: number; height: number }`. State specs become `StateSpec & { row?: number; frames?: number; fps?: number; clip?: string }`.
  - `CharacterRenderer` gains an optional `hitMask?(): HitMask | null`. Sprite keeps `image`, and `maskForPack` is unchanged.
  - In `renderer3d.ts`:
    - `export function clipFor(manifest: PackManifest, state: CharState, available: string[]): string | null`. Resolution order: the state's clip if available, then the fallback_state clip, then the idle clip; otherwise `null`.
    - `export function frameCamera(box: { min: [number, number, number]; max: [number, number, number] }, aspect: number, fovDeg: number): { distance: number; target: [number, number, number] }`. It fits the box height and width with 10% margin; the target is the box center.
    - `export async function createRenderer3d(manifest: PackManifest, base: string, scale: number): Promise<CharacterRenderer>`.
  - In `mask.ts`: `export function masksEqual(a: HitMask | null, b: HitMask | null): boolean`. Also `export function maskFromCanvas(canvas: HTMLCanvasElement, grid = 32): HitMask | null`, which reuses `computeAlphaMask` with one frame (col 0, row 0) of the canvas size.

- [ ] **Step 1: Write failing tests.**
  - `renderer3d.test.ts`:
    - `clipFor` returns the state clip when present.
    - When the state's clip is absent from `available`, it returns the fallback clip.
    - It returns `null` when nothing matches.
    - `frameCamera` for a unit box at aspect 1 and fov 30 gives a target `[0,0.5,0]` (box min `[−0.5,0,−0.5]`, max `[0.5,1,0.5]`) and a distance > 0. A 2× taller box gives roughly 2× the distance (within 1%).
    - Import only the pure functions. The test must not instantiate WebGL.
  - `mask.test.ts`:
    - `masksEqual(null,null)` is true.
    - Same cells give true; one differing cell gives false.
    - Mask vs null gives false.

- [ ] **Step 2: Run** `npx vitest run src/overlay`. Expected: the new tests fail.

- [ ] **Step 3: Implement.**
  - `npm i three @pixiv/three-vrm` and `npm i -D @types/three`.
  - `renderer.ts` `createRenderer`:
    - `if (manifest.renderer !== "sprite") return (await import("./renderer3d")).createRenderer3d(manifest, base, scale);`
    - Replace the `// shortcut: sprite only` comment.
  - `createRenderer3d` for `gltf`:
    - `WebGLRenderer({ alpha: true, antialias: true, preserveDrawingBuffer: true })`, `setClearColor(0, 0)`, `setPixelRatio(devicePixelRatio)`, size `model.width*scale × model.height*scale`.
    - `GLTFLoader.loadAsync(base + model.file)`.
    - `PerspectiveCamera` fov 30, framed by `frameCamera`. Lights: ambient 0.8 + directional 1.2.
    - `AnimationMixer` playing `clipFor(...)`. `loop` states use `LoopRepeat`; others use `LoopOnce` + `clampWhenFinished`. Crossfade 0.2 s on change.
    - `draw(now)` advances the mixer by the real dt and renders.
    - `hitMask()` returns `maskFromCanvas(canvas)`.
    - `dispose()` calls `renderer.dispose()`, `forceContextLoss()`, and disposes geometries/materials by traversal, then removes the canvas.
  - `main.ts`:
    - `mask: renderer.image ? maskForPack(...) : renderer.hitMask?.() ?? null`.
    - Add a 1000 ms interval that, for pals with `hitMask`, recomputes the mask and calls `reportHitRegions()` only when `!masksEqual(old, new)`. Clear it on unload with the other timers.
    - Recomputing every 1 s covers 3D silhouettes that change with animation.
  - Add `// shortcut: mask sampled once per second, so fast limbs can briefly click through; sample per frame if users notice.`
  - `scripts/gen-sample-3d-pack.mjs`:
    - Writes `samples/box_buddy/{manifest.json,box_buddy.glb}` and zips them to `samples/box_buddy.zip`, with no new dependency.
    - Build the GLB by hand: an 8-vertex colored box and two animation clips, `Idle` (slow Y rotation) and `Happy` (scale bounce). Write the zip yourself with stored (method 0) entries and the CRC from Node's built-in `zlib.crc32` (available on Node ≥ 22.2), so no dependency is needed.
    - Manifest: renderer `gltf`, model 160×160, `idle` → `Idle`, `happy` → `Happy`, `fallback_state` idle.
    - Add `samples/` to `.gitignore`.

- [ ] **Step 4: Run.**
  - `npm test` and `npm run lint`: expected green.
  - `npm run build`: expected output lists a separate chunk containing three. The `overlay-*.js` entry chunk stays under 60 kB. Record the sizes in the report.
  - `node scripts/gen-sample-3d-pack.mjs`, then `cargo test` is unaffected. Import the zip once through a scratch Rust test or manually, and record the result in the report.

- [ ] **Step 5: Commit** `feat(overlay): lazy glTF renderer with canvas hit mask`.

### Task 4: VrmRenderer (expressions + procedural idle)

**Files:**
- Modify: `src/overlay/renderer3d.ts`, `src/overlay/renderer3d.test.ts`

**Interfaces:**
- Consumes: `createRenderer3d`, `clipFor`, `frameCamera` (Task 3).
- Produces:
  - `export function expressionFor(state: CharState): Partial<Record<"happy" | "surprised" | "relaxed" | "aa", number>>`. Mapping: `happy` → `{happy:1}`, `alert` → `{surprised:1}`, `sleep` → `{relaxed:1}`, `talk` → `{aa:0.5}` (the mouth flap is modulated in draw), anything else → `{}`.
  - `export function vrmOrThrow<T>(userData: { vrm?: T }): T`. It throws `Error("not a VRM model")` when missing.

- [ ] **Step 1: Write failing tests.**
  - `expressionFor` returns the four mappings above. It returns `{}` for `idle`.
  - `vrmOrThrow({})` throws "not a VRM model".
  - `vrmOrThrow({ vrm: 1 })` returns 1.

- [ ] **Step 2: Run** `npx vitest run src/overlay/renderer3d.test.ts`. Expected: it fails.

- [ ] **Step 3: Implement the `vrm` branch of `createRenderer3d`.**
  - Dynamic-import `@pixiv/three-vrm` inside the branch only.
  - Register `VRMLoaderPlugin`. Run `vrmOrThrow(gltf.userData)`, `VRMUtils.removeUnnecessaryVertices`, `VRMUtils.combineSkeletons` and `VRMUtils.rotateVRM0`.
  - Each frame:
    - Ease expression weights toward `expressionFor(state)` (lerp factor `1 - exp(-10·dt)`).
    - `talk` modulates `aa` with `0.5 + 0.5·sin(now/90)`.
    - Blink every 3–6 s unless `happy` > 0.5.
    - Breathing: `chest` rotation x `0.02·sin(t·1.6)`.
    - If `clipFor` gives a clip in the file, play it through the mixer as gltf does; the procedural layers stay on top.
    - Call `vrm.update(dt)`.
  - Port the blink and breathing constants from `legacy-electron/src/renderer/vrmAvatar.js` and its `anim.js` Blinker, simplified: no cursor look-at, no actions.
  - Dispose with `VRMUtils.deepDispose(vrm.scene)` plus the gltf dispose path.

- [ ] **Step 4: Run** the full gate:
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `npm run lint`
  - `npm test`
  - `npm run build`

  Expected: green, and three-vrm in its own chunk, not in the gltf-only chunk path.

- [ ] **Step 5: Commit** `feat(overlay): VRM renderer with expressions and procedural idle`.
