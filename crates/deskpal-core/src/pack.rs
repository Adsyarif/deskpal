//! Character pack manifest schema and cheap binary header probes. Pure: the
//! importer (storage crate) owns all file handling.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::ValidationError;

pub const PACK_STATES: [&str; 7] = ["idle", "walk", "talk", "alert", "happy", "sleep", "drag"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateSpec {
    #[serde(default)]
    pub row: u32,
    #[serde(default)]
    pub frames: u32,
    #[serde(default)]
    pub fps: u32,
    pub r#loop: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u32>,
    /// 3D only: animation clip name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelSpec {
    pub file: String,
    pub width: u32,
    pub height: u32,
}

pub const MAX_MODEL_VERTICES: u64 = 150_000;
pub const MAX_MODEL_IMAGES: usize = 16;
/// Morph-target POSITION entries (VRM blendshapes), budgeted apart from base vertices.
pub const MAX_MODEL_MORPH_VERTICES: u64 = 2_000_000;
/// Sum of decoded accessor bytes (count x components x component size, sparse included);
/// bounds what a loader allocates before the vertex budgets are checked.
pub const MAX_MODEL_ACCESSOR_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpriteSpec {
    pub image: String,
    pub frame_width: u32,
    pub frame_height: u32,
    pub columns: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capabilities {
    pub can_walk: bool,
    pub has_expressions: bool,
    pub has_voice: bool,
    pub can_sit_on_window: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackManifest {
    pub manifest_version: u32,
    pub id: String,
    pub name: String,
    pub renderer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<SpriteSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelSpec>,
    pub states: BTreeMap<String, StateSpec>,
    pub fallback_state: String,
    pub anchor: Point,
    pub bubble_offset: Point,
    pub floor_mode: String,
    pub capabilities: Capabilities,
    /// state -> sound file name inside the pack.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sounds: BTreeMap<String, String>,
}

impl PackManifest {
    /// Sheet rows implied by the states (highest used row + 1).
    pub fn rows(&self) -> u32 {
        if self.sprite.is_none() {
            return 0;
        }
        self.states.values().map(|s| s.row).max().unwrap_or(0) + 1
    }
}

fn err(field: &str, message: impl Into<String>) -> ValidationError {
    ValidationError {
        field: field.to_owned(),
        message: message.into(),
    }
}

fn in_range(field: &str, v: u32, lo: u32, hi: u32) -> Result<(), ValidationError> {
    if (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(err(field, format!("must be {lo}..={hi}")))
    }
}

/// A file name safe on every OS: no separators, no Windows-reserved device
/// names or characters, no leading dot, no trailing dot or space.
pub fn is_plain_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && matches!(stem.as_bytes()[3], b'1'..=b'9'));
    !name.is_empty()
        && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !name.chars().any(char::is_control)
        && !name.starts_with('.')
        && !name.ends_with(['.', ' '])
        && !reserved
}

/// `^[a-z0-9_]{3,40}$`
pub fn is_valid_pack_id(id: &str) -> bool {
    (3..=40).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// A bare file name with the given extension.
fn plain_file(field: &str, name: &str, ext: &str) -> Result<(), ValidationError> {
    if is_plain_name(name) && name.to_ascii_lowercase().ends_with(ext) {
        Ok(())
    } else {
        Err(err(field, format!("must be a plain *{ext} file name")))
    }
}

pub fn validate_manifest(bytes: &[u8]) -> Result<PackManifest, ValidationError> {
    let mut m: PackManifest =
        serde_json::from_slice(bytes).map_err(|e| err("manifest", e.to_string()))?;
    if m.manifest_version != 2 {
        return Err(err("manifest_version", "must be 2"));
    }
    if !is_valid_pack_id(&m.id) {
        return Err(err("id", "must match ^[a-z0-9_]{3,40}$"));
    }
    if m.name.trim().is_empty() || m.name.chars().count() > 60 {
        return Err(err("name", "must be 1..=60 characters"));
    }
    let ext = match m.renderer.as_str() {
        "sprite" => None,
        "gltf" => Some(".glb"),
        "vrm" => Some(".vrm"),
        "live2d" => Some(".model3.json"),
        _ => return Err(err("renderer", "must be sprite, gltf, vrm or live2d")),
    };
    match (ext, &m.sprite, &m.model) {
        (None, None, _) => return Err(err("sprite", "required for the sprite renderer")),
        (None, _, Some(_)) => return Err(err("model", "not allowed for the sprite renderer")),
        (Some(_), _, None) => return Err(err("model", "required for model renderers")),
        (Some(_), Some(_), _) => return Err(err("sprite", "not allowed for model renderers")),
        _ => {}
    }
    if let Some(sp) = &m.sprite {
        plain_file("sprite.image", &sp.image, ".png")?;
        in_range("sprite.frame_width", sp.frame_width, 16, 1024)?;
        in_range("sprite.frame_height", sp.frame_height, 16, 1024)?;
        in_range("sprite.columns", sp.columns, 1, 64)?;
    }
    if let (Some(ext), Some(md)) = (ext, &m.model) {
        plain_file("model.file", &md.file, ext)?;
        in_range("model.width", md.width, 16, 1024)?;
        in_range("model.height", md.height, 16, 1024)?;
    }
    if !PACK_STATES.contains(&m.fallback_state.as_str()) {
        return Err(err("fallback_state", "must be a known state"));
    }
    if !m.states.contains_key("idle") {
        return Err(err("states.idle", "idle state is required"));
    }
    for (name, s) in &m.states {
        let f = |k: &str| format!("states.{name}.{k}");
        if !PACK_STATES.contains(&name.as_str()) {
            return Err(err(&format!("states.{name}"), "unknown state"));
        }
        if let Some(sp) = &m.sprite {
            in_range(&f("row"), s.row, 0, 63)?;
            in_range(&f("frames"), s.frames, 1, sp.columns)?;
            in_range(&f("fps"), s.fps, 1, 60)?;
        }
        if let Some(d) = s.duration_ms {
            in_range(&f("duration_ms"), d, 1, 60_000)?;
        }
        if let Some(c) = &s.clip {
            if !(1..=64).contains(&c.chars().count()) {
                return Err(err(&f("clip"), "must be 1..=64 characters"));
            }
        }
    }
    if let Some(sp) = &m.sprite {
        let (w, h) = (sp.columns * sp.frame_width, m.rows() * sp.frame_height);
        if w > 4096 || h > 4096 {
            return Err(err("sprite", format!("sheet {w}x{h} exceeds 4096x4096")));
        }
    }
    for (state, file) in &m.sounds {
        if !PACK_STATES.contains(&state.as_str()) {
            return Err(err(&format!("sounds.{state}"), "unknown state"));
        }
        plain_file(&format!("sounds.{state}"), file, ".wav")?;
    }
    // Fall back to the declared fallback state, or idle if that one is absent too.
    let fill = m
        .states
        .get(&m.fallback_state)
        .unwrap_or(&m.states["idle"])
        .clone();
    for s in PACK_STATES {
        m.states.entry(s.to_owned()).or_insert_with(|| fill.clone());
    }
    Ok(m)
}

/// Width and height from a PNG IHDR chunk, or `None` if the header is not PNG.
pub fn png_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || bytes[..8] != *b"\x89PNG\r\n\x1a\n" || bytes[12..16] != *b"IHDR" {
        return None;
    }
    let be = |i: usize| u32::from_be_bytes(bytes[i..i + 4].try_into().unwrap());
    Some((be(16), be(20)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlbInfo {
    pub vertices: u64,
    pub morph_vertices: u64,
    pub images: usize,
}

/// Header and JSON-chunk probe of a GLB v2 container. `Err(reason)` on any malformation,
/// external (non-`data:`) URI or oversized accessor total. Budgets on the returned counts
/// are the caller's. The JSON stays core-internal; it never crosses IPC.
pub fn glb_info(bytes: &[u8]) -> Result<GlbInfo, &'static str> {
    const BAD: &str = "is not a valid GLB v2 file";
    if bytes.len() < 20 {
        return Err(BAD);
    }
    let le = |i: usize| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
    if bytes[..4] != *b"glTF" || le(4) != 2 || le(8) as usize != bytes.len() {
        return Err(BAD);
    }
    let len = le(12) as usize;
    if bytes[16..20] != *b"JSON" || len > bytes.len() - 20 {
        return Err(BAD);
    }
    let v: serde_json::Value = serde_json::from_slice(&bytes[20..20 + len]).map_err(|_| BAD)?;
    let list = |k: &str| v.get(k).and_then(|a| a.as_array()).map_or(&[][..], |a| a);
    let (images, buffers) = (list("images"), list("buffers"));
    let external = |x: &serde_json::Value| {
        x.get("uri")
            .is_some_and(|u| !u.as_str().is_some_and(|s| s.starts_with("data:")))
    };
    if images.iter().chain(buffers).any(external) {
        return Err("references external files (only embedded data is allowed)");
    }
    let accessors = list("accessors");
    let mut total = 0u64;
    for a in accessors {
        if a.get("bufferView").is_none() && a.get("sparse").is_none() {
            return Err("has an accessor without data");
        }
        let count = a.get("count").and_then(|c| c.as_u64()).ok_or(BAD)?;
        let comps: u64 = match a.get("type").and_then(|t| t.as_str()) {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") | Some("MAT2") => 4,
            Some("MAT3") => 9,
            Some("MAT4") => 16,
            _ => return Err(BAD),
        };
        let size: u64 = match a.get("componentType").and_then(|c| c.as_u64()) {
            Some(5120 | 5121) => 1,
            Some(5122 | 5123) => 2,
            Some(5125 | 5126) => 4,
            _ => return Err(BAD),
        };
        total = total.saturating_add(count.saturating_mul(comps * size));
    }
    if total > MAX_MODEL_ACCESSOR_BYTES {
        return Err("has too much geometry data");
    }
    let count_of = |idx: &serde_json::Value| -> Result<u64, &'static str> {
        accessors
            .get(usize::try_from(idx.as_u64().ok_or(BAD)?).map_err(|_| BAD)?)
            .and_then(|a| a.get("count")?.as_u64())
            .ok_or(BAD)
    };
    let (mut vertices, mut morph_vertices) = (0u64, 0u64);
    for prim in list("meshes").iter().flat_map(|m| {
        m.get("primitives")
            .and_then(|p| p.as_array())
            .into_iter()
            .flatten()
    }) {
        if let Some(idx) = prim.pointer("/attributes/POSITION") {
            vertices = vertices.saturating_add(count_of(idx)?);
        }
        for t in prim
            .get("targets")
            .and_then(|t| t.as_array())
            .into_iter()
            .flatten()
        {
            if let Some(idx) = t.get("POSITION") {
                morph_vertices = morph_vertices.saturating_add(count_of(idx)?);
            }
        }
    }
    Ok(GlbInfo {
        vertices,
        morph_vertices,
        images: images.len(),
    })
}

/// Files a Cubism 3/4 `.model3.json` references. Every reference must be a plain
/// name in the pack root (flat packs only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Live2dRefs {
    pub moc: String,
    pub textures: Vec<String>,
    /// physics, pose, display info, user data, expressions and motions (all JSON).
    pub json: Vec<String>,
}

/// Parses a `.model3.json`. Motion `Sound` entries are ignored (never loaded).
// shortcut: flat packs only (no subfolders), upgrade with a path-segment validator in importer + protocol.
pub fn live2d_refs(bytes: &[u8]) -> Result<Live2dRefs, String> {
    let v: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| format!("is not valid JSON: {e}"))?;
    if v.get("Version").and_then(|x| x.as_u64()) != Some(3) {
        return Err("must have \"Version\": 3 (Cubism 3/4)".into());
    }
    let refs = v.get("FileReferences").ok_or("has no FileReferences")?;
    let plain = |x: &serde_json::Value, ext: &str| -> Result<String, String> {
        let n = x.as_str().ok_or("has a non-string file reference")?;
        if is_plain_name(n) && n.to_ascii_lowercase().ends_with(ext) {
            Ok(n.to_owned())
        } else {
            Err(format!(
                "references '{n}': must be a plain *{ext} name in the pack root"
            ))
        }
    };
    let moc = plain(refs.get("Moc").ok_or("has no Moc reference")?, ".moc3")?;
    let textures = refs
        .get("Textures")
        .and_then(|t| t.as_array())
        .ok_or("has no Textures")?
        .iter()
        .map(|t| plain(t, ".png"))
        .collect::<Result<Vec<_>, _>>()?;
    if textures.is_empty() || textures.len() > MAX_MODEL_IMAGES {
        return Err(format!("must have 1..={MAX_MODEL_IMAGES} textures"));
    }
    let mut json = Vec::new();
    for k in ["Physics", "Pose", "DisplayInfo", "UserData"] {
        if let Some(x) = refs.get(k) {
            json.push(plain(x, ".json")?);
        }
    }
    for e in refs
        .get("Expressions")
        .and_then(|e| e.as_array())
        .into_iter()
        .flatten()
    {
        json.push(plain(
            e.get("File").ok_or("has an expression without File")?,
            ".json",
        )?);
    }
    let motions = refs.get("Motions").and_then(|m| m.as_object());
    for list in motions.into_iter().flat_map(|m| m.values()) {
        for m in list
            .as_array()
            .ok_or("has a motion group that is not a list")?
        {
            json.push(plain(
                m.get("File").ok_or("has a motion without File")?,
                ".json",
            )?);
        }
    }
    json.sort();
    json.dedup();
    Ok(Live2dRefs {
        moc,
        textures,
        json,
    })
}

/// Duration of a canonical 44-byte-header PCM WAV.
// shortcut: assumes `fmt ` then `data` chunks back to back (no LIST chunk), upgrade by walking RIFF chunks.
pub fn wav_duration_ms(bytes: &[u8]) -> Option<u32> {
    if bytes.len() < 44 || bytes[..4] != *b"RIFF" || bytes[8..12] != *b"WAVE" {
        return None;
    }
    if bytes[12..16] != *b"fmt " || bytes[36..40] != *b"data" {
        return None;
    }
    let le = |i: usize| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
    let (rate, size) = (le(28) as u64, le(40) as u64);
    if rate == 0 {
        return None;
    }
    u32::try_from(size * 1000 / rate).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(edit: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
        let mut v = serde_json::json!({
            "manifest_version": 2, "id": "my_pal", "name": "My Pal", "renderer": "sprite",
            "sprite": {"image": "sheet.png", "frame_width": 128, "frame_height": 128, "columns": 4},
            "states": {"idle": {"row": 0, "frames": 4, "fps": 4, "loop": true}},
            "fallback_state": "idle",
            "anchor": {"x": 64, "y": 120}, "bubble_offset": {"x": 0, "y": -4},
            "floor_mode": "ground",
            "capabilities": {"can_walk": true, "has_expressions": false, "has_voice": false, "can_sit_on_window": false}
        });
        edit(&mut v);
        serde_json::to_vec(&v).unwrap()
    }

    fn glb(json: &str) -> Vec<u8> {
        let mut j = json.as_bytes().to_vec();
        while !j.len().is_multiple_of(4) {
            j.push(b' ');
        }
        let mut b = b"glTF".to_vec();
        b.extend_from_slice(&2u32.to_le_bytes());
        b.extend_from_slice(&((20 + j.len()) as u32).to_le_bytes());
        b.extend_from_slice(&(j.len() as u32).to_le_bytes());
        b.extend_from_slice(b"JSON");
        b.extend_from_slice(&j);
        b
    }

    fn model(renderer: &str, file: &str) -> Vec<u8> {
        manifest(|v| {
            v.as_object_mut().unwrap().remove("sprite");
            v["renderer"] = renderer.into();
            v["model"] = serde_json::json!({"file": file, "width": 256, "height": 256});
            v["states"] = serde_json::json!({"idle": {"loop": true, "clip": "Idle"}});
        })
    }

    #[test]
    fn live2d_manifest_needs_model3_json() {
        assert!(validate_manifest(&model("live2d", "hiyori.model3.json")).is_ok());
        let e = validate_manifest(&model("live2d", "hiyori.json")).unwrap_err();
        assert_eq!(e.field, "model.file");
    }

    #[test]
    fn live2d_refs_lists_every_file() {
        let r = live2d_refs(br#"{"Version":3,"FileReferences":{"Moc":"a.moc3","Textures":["t0.png","t1.png"],
            "Physics":"a.physics3.json","Expressions":[{"Name":"f","File":"f.exp3.json"}],
            "Motions":{"Idle":[{"File":"idle.motion3.json","Sound":"x.wav"}],"Tap":[{"File":"idle.motion3.json"}]}}}"#)
            .unwrap();
        assert_eq!(r.moc, "a.moc3");
        assert_eq!(r.textures, ["t0.png", "t1.png"]);
        assert_eq!(
            r.json,
            ["a.physics3.json", "f.exp3.json", "idle.motion3.json"]
        );
    }

    #[test]
    fn live2d_refs_rejects_subfolders_and_bad_versions() {
        let sub = br#"{"Version":3,"FileReferences":{"Moc":"a.moc3","Textures":["tex/t0.png"]}}"#;
        assert!(live2d_refs(sub).unwrap_err().contains("tex/t0.png"));
        let up = br#"{"Version":3,"FileReferences":{"Moc":"../a.moc3","Textures":["t.png"]}}"#;
        assert!(live2d_refs(up).is_err());
        let v2 = br#"{"Version":2,"FileReferences":{"Moc":"a.moc3","Textures":["t.png"]}}"#;
        assert!(live2d_refs(v2).is_err());
        let none = br#"{"Version":3,"FileReferences":{"Moc":"a.moc3","Textures":[]}}"#;
        assert!(live2d_refs(none).is_err());
    }

    #[test]
    fn renderer_must_be_known() {
        let b = manifest(|v| v["renderer"] = "spine".into());
        assert_eq!(validate_manifest(&b).unwrap_err().field, "renderer");
    }

    #[test]
    fn gltf_manifest_requires_model() {
        let b = manifest(|v| v["renderer"] = "gltf".into());
        assert_eq!(validate_manifest(&b).unwrap_err().field, "model");
        let b = manifest(|v| {
            v["renderer"] = "gltf".into();
            v["model"] = serde_json::json!({"file": "a.glb", "width": 64, "height": 64});
        });
        assert_eq!(validate_manifest(&b).unwrap_err().field, "sprite");
    }

    #[test]
    fn model_file_extension_matches_renderer() {
        let e = validate_manifest(&model("gltf", "a.vrm")).unwrap_err();
        assert_eq!(e.field, "model.file");
        assert!(validate_manifest(&model("vrm", "a.vrm")).is_ok());
        assert!(validate_manifest(&model("gltf", "a.glb")).is_ok());
    }

    #[test]
    fn model_size_in_range() {
        let mut v: serde_json::Value = serde_json::from_slice(&model("gltf", "a.glb")).unwrap();
        v["model"]["width"] = 15.into();
        let e = validate_manifest(&serde_json::to_vec(&v).unwrap()).unwrap_err();
        assert_eq!(e.field, "model.width");
    }

    #[test]
    fn three_d_states_accept_clip_without_row() {
        let m = validate_manifest(&model("gltf", "a.glb")).unwrap();
        assert_eq!(m.states["idle"].clip.as_deref(), Some("Idle"));
        assert_eq!(m.rows(), 0);
        let mut v: serde_json::Value = serde_json::from_slice(&model("gltf", "a.glb")).unwrap();
        v["states"]["idle"]["clip"] = "x".repeat(65).into();
        let e = validate_manifest(&serde_json::to_vec(&v).unwrap()).unwrap_err();
        assert_eq!(e.field, "states.idle.clip");
    }

    #[test]
    fn sprite_manifest_still_valid_without_model() {
        let m = validate_manifest(&manifest(|_| {})).unwrap();
        let s = serde_json::to_string(&m).unwrap();
        assert!(!s.contains("\"model\"") && !s.contains("\"clip\""));
    }

    #[test]
    fn glb_info_reads_counts() {
        let b = glb(
            r#"{"asset":{"version":"2.0"},"accessors":[{"count":10,"bufferView":0,"type":"VEC3","componentType":5126},{"count":20,"bufferView":0,"type":"VEC3","componentType":5126}],
            "meshes":[{"primitives":[{"attributes":{"POSITION":0}}]},{"primitives":[{"attributes":{"POSITION":1}}]}],
            "images":[{"uri":"data:image/png;base64,AA=="}]}"#,
        );
        assert_eq!(
            glb_info(&b),
            Ok(GlbInfo {
                vertices: 30,
                morph_vertices: 0,
                images: 1
            })
        );
    }

    #[test]
    fn glb_info_counts_morph_targets() {
        let b = glb(
            r#"{"accessors":[{"count":10,"bufferView":0,"type":"VEC3","componentType":5126},{"count":10,"bufferView":0,"type":"VEC3","componentType":5126}],
            "meshes":[{"primitives":[{"attributes":{"POSITION":0},"targets":[{"POSITION":1}]}]}]}"#,
        );
        assert_eq!(
            glb_info(&b).map(|i| (i.vertices, i.morph_vertices)),
            Ok((10, 10))
        );
    }

    #[test]
    fn glb_info_reports_specific_reasons() {
        let b = glb(
            r#"{"accessors":[{"count":20000000,"bufferView":0,"type":"VEC3","componentType":5126}]}"#,
        );
        assert_eq!(glb_info(&b), Err("has too much geometry data"));
        let b = glb(r#"{"images":[{"uri":"tex.png"}]}"#);
        assert_eq!(
            glb_info(&b),
            Err("references external files (only embedded data is allowed)")
        );
        assert_eq!(glb_info(b"nope"), Err("is not a valid GLB v2 file"));
    }

    #[test]
    fn glb_info_morph_targets_do_not_eat_base_budget() {
        // 10k-vertex face with 60 blendshapes: 600k morph entries, base stays 10k.
        let targets = vec![r#"{"POSITION":1}"#; 60].join(",");
        let b = glb(&format!(
            r#"{{"accessors":[{{"count":10000,"bufferView":0,"type":"VEC3","componentType":5126}},{{"count":10000,"sparse":{{}},"type":"VEC3","componentType":5126}}],
            "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"targets":[{targets}]}}]}}]}}"#
        ));
        let info = glb_info(&b).unwrap();
        assert_eq!((info.vertices, info.morph_vertices), (10_000, 600_000));
        assert!(
            info.vertices <= MAX_MODEL_VERTICES && info.morph_vertices <= MAX_MODEL_MORPH_VERTICES
        );
    }

    #[test]
    fn glb_info_budgets_bytes_not_counts() {
        // 3M MAT4 floats = 192 MiB decoded: over budget even though the count is modest.
        let b = glb(
            r#"{"accessors":[{"count":3000000,"bufferView":0,"type":"MAT4","componentType":5126}]}"#,
        );
        assert_eq!(glb_info(&b), Err("has too much geometry data"));
        let b = glb(
            r#"{"accessors":[{"count":3000000,"sparse":{},"type":"SCALAR","componentType":5121}]}"#,
        );
        assert!(glb_info(&b).is_ok());
        let b =
            glb(r#"{"accessors":[{"count":1,"bufferView":0,"type":"VEC9","componentType":5126}]}"#);
        assert!(glb_info(&b).is_err());
    }

    #[test]
    fn glb_info_rejects_huge_total_accessor_count() {
        let b = glb(
            r#"{"accessors":[{"count":20000000,"bufferView":0,"type":"VEC3","componentType":5126}]}"#,
        );
        assert!(glb_info(&b).is_err());
    }

    #[test]
    fn glb_info_rejects_accessor_without_buffer_view() {
        let b = glb(r#"{"accessors":[{"count":10}]}"#);
        assert!(glb_info(&b).is_err());
        let b =
            glb(r#"{"accessors":[{"count":10,"sparse":{},"type":"VEC3","componentType":5126}]}"#);
        assert!(glb_info(&b).is_ok());
    }

    #[test]
    fn glb_info_rejects_truncated_and_overrun() {
        let good = glb(r#"{"asset":{"version":"2.0"}}"#);
        assert!(glb_info(&good).is_ok());
        assert!(glb_info(&good[..19]).is_err());
        let mut bad = good.clone();
        bad[0] = b'X';
        assert!(glb_info(&bad).is_err());
        let mut bad = good.clone();
        bad[4] = 1;
        assert!(glb_info(&bad).is_err());
        let mut bad = good.clone();
        bad[8] += 4;
        assert!(glb_info(&bad).is_err());
        let mut bad = good.clone();
        bad[12] = 0xff;
        assert!(glb_info(&bad).is_err());
    }

    #[test]
    fn glb_info_rejects_external_uri() {
        let b = glb(r#"{"buffers":[{"uri":"model.bin"}]}"#);
        assert!(glb_info(&b).is_err());
        let b = glb(r#"{"images":[{"uri":"data:image/png;base64,AA=="}]}"#);
        assert!(glb_info(&b).is_ok());
    }

    #[test]
    fn manifest_requires_idle() {
        let b = manifest(|v| {
            v["states"] =
                serde_json::json!({"walk": {"row": 1, "frames": 4, "fps": 8, "loop": true}})
        });
        assert_eq!(validate_manifest(&b).unwrap_err().field, "states.idle");
    }

    #[test]
    fn manifest_fills_missing_states() {
        let m = validate_manifest(&manifest(|_| {})).unwrap();
        for s in PACK_STATES {
            assert_eq!(m.states[s], m.states["idle"], "{s}");
        }
    }

    #[test]
    fn manifest_rejects_bad_id() {
        let b = manifest(|v| v["id"] = "Bad-Id".into());
        assert_eq!(validate_manifest(&b).unwrap_err().field, "id");
    }

    #[test]
    fn manifest_rejects_frame_out_of_range() {
        let b = manifest(|v| v["sprite"]["frame_width"] = 8.into());
        assert!(validate_manifest(&b).is_err());
    }

    #[test]
    fn plain_name_rejects_reserved_and_odd_names() {
        for bad in [
            "CON.png",
            "nul.wav",
            "Com1.png",
            "lpt9.txt",
            "aux",
            "a*b.png",
            "a?.png",
            "a\"b.png",
            "a<b.png",
            "a>b.png",
            "a|b.png",
            "a:b.png",
            "a.png.",
            "a.png ",
            ".hidden.png",
            "a/b.png",
            "a\\b.png",
        ] {
            assert!(!is_plain_name(bad), "{bad}");
        }
        for ok in [
            "sheet.png",
            "com10.png",
            "console.png",
            "talk.wav",
            "COM0.png",
        ] {
            assert!(is_plain_name(ok), "{ok}");
        }
    }

    #[test]
    fn png_dims_reads_ihdr() {
        let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
        b.extend_from_slice(&13u32.to_be_bytes());
        b.extend_from_slice(b"IHDR");
        b.extend_from_slice(&512u32.to_be_bytes());
        b.extend_from_slice(&896u32.to_be_bytes());
        b.extend_from_slice(&[8, 6, 0, 0, 0]);
        assert_eq!(b.len(), 29);
        assert_eq!(png_dims(&b), Some((512, 896)));
        assert_eq!(png_dims(b"garbage garbage garbage garbage"), None);
    }

    #[test]
    fn wav_duration() {
        let mut b = b"RIFF".to_vec();
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&[1, 0, 1, 0]);
        b.extend_from_slice(&8000u32.to_le_bytes());
        b.extend_from_slice(&16000u32.to_le_bytes());
        b.extend_from_slice(&[2, 0, 16, 0]);
        b.extend_from_slice(b"data");
        b.extend_from_slice(&32000u32.to_le_bytes());
        assert_eq!(b.len(), 44);
        assert_eq!(wav_duration_ms(&b), Some(2000));
        assert_eq!(wav_duration_ms(b"nope"), None);
    }
}
