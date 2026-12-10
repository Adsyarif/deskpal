//! Character pack importer. Unpacks an untrusted zip into a staging dir,
//! checks every stage, then moves it into `packs_dir/<id>` in one rename.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use deskpal_core::pack::{
    glb_info, is_plain_name, live2d_refs, png_dims, validate_manifest, wav_duration_ms,
    MAX_MODEL_IMAGES, MAX_MODEL_MORPH_VERTICES, MAX_MODEL_VERTICES,
};

use crate::repo::{self, PackRow};
use crate::{Db, Result, StorageError};

const MAX_ZIP_BYTES: u64 = 20 * 1024 * 1024;
const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 50 * 1024 * 1024;
const MAX_ENTRIES: usize = 200;
const MAX_WAV_BYTES: usize = 2 * 1024 * 1024;
const MAX_WAV_MS: u32 = 15_000;
const BUILTIN_ID: &str = "pal_classic";
const MANIFEST: &str = "manifest.json";

#[derive(Debug, Clone)]
pub struct ImportReport {
    pub pack: PackRow,
    pub warnings: Vec<String>,
}

fn pack_err(msg: impl Into<String>) -> StorageError {
    StorageError::Pack(msg.into())
}

/// Removes the staging dir on every exit path unless disarmed after the rename.
struct Staging {
    path: PathBuf,
    armed: bool,
}

impl Drop for Staging {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

pub fn import_pack(db: &Db, packs_dir: &Path, zip_path: &Path) -> Result<ImportReport> {
    if fs::metadata(zip_path)?.len() > MAX_ZIP_BYTES {
        return Err(pack_err("zip is larger than 20 MB"));
    }
    let mut zip = zip::ZipArchive::new(File::open(zip_path)?)
        .map_err(|e| pack_err(format!("not a valid zip: {e}")))?;
    if zip.len() > MAX_ENTRIES {
        return Err(pack_err(format!("more than {MAX_ENTRIES} entries")));
    }
    fs::create_dir_all(packs_dir)?;
    let mut stage = Staging {
        path: packs_dir.join(format!(".staging-{}", uuid::Uuid::new_v4())),
        armed: true,
    };
    fs::create_dir(&stage.path)?;

    // Stage 2: names, extensions, and byte caps enforced on bytes actually streamed.
    let mut total = 0u64;
    let mut seen = HashSet::new();
    // Exact-case names; the Windows FS is case-insensitive, so manifest refs must match these.
    let mut names = HashSet::new();
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| pack_err(format!("unreadable entry: {e}")))?;
        let name = entry_name(&entry)?;
        if !seen.insert(name.to_ascii_lowercase()) {
            return Err(pack_err(format!("duplicate entry: {name}")));
        }
        let allowed = MAX_FILE_BYTES.min(MAX_TOTAL_BYTES - total);
        let mut out = File::create(stage.path.join(&name))?;
        let n = std::io::copy(&mut (&mut entry).take(allowed + 1), &mut out)
            .map_err(|e| pack_err(format!("cannot read {name}: {e}")))?;
        if n > allowed {
            return Err(pack_err(if allowed == MAX_FILE_BYTES {
                format!("{name} is larger than 20 MB")
            } else {
                "pack is larger than 50 MB uncompressed".into()
            }));
        }
        total += n;
        names.insert(name);
    }

    // Stage 3: manifest. `rows()` is only called after validation succeeded.
    let raw = fs::read(stage.path.join(MANIFEST)).map_err(|_| pack_err("manifest.json missing"))?;
    let mut m =
        validate_manifest(&raw).map_err(|e| pack_err(format!("{}: {}", e.field, e.message)))?;
    let dest = packs_dir.join(&m.id);
    let exists = db.read(|c| Ok(repo::list_packs(c)?.iter().any(|p| p.id == m.id)))?;
    // A dir without a row is an orphan (e.g. after a backup restore); it is replaced below.
    if m.id == BUILTIN_ID || exists {
        return Err(StorageError::Conflict(format!(
            "pack '{}' already exists",
            m.id
        )));
    }

    // Stage 4: sprite PNG dims must match the declared grid; model files must be sane GLBs.
    let read_named = |n: &str| {
        Some(n)
            .filter(|n| names.contains(*n))
            .and_then(|n| fs::read(stage.path.join(n)).ok())
            .ok_or_else(|| pack_err(format!("{n} missing (names are case-sensitive)")))
    };
    if let Some(sprite) = &m.sprite {
        let (ew, eh) = (
            sprite.columns * sprite.frame_width,
            m.rows() * sprite.frame_height,
        );
        let png = read_named(&sprite.image)?;
        match png_dims(&png) {
            Some((w, h)) if (w, h) == (ew, eh) && w <= 4096 && h <= 4096 => {}
            Some((w, h)) => {
                return Err(pack_err(format!(
                    "{} is {w}x{h} but the manifest requires {ew}x{eh}",
                    sprite.image
                )))
            }
            None => return Err(pack_err(format!("{} is not a PNG", sprite.image))),
        }
    } else if let (Some(model), "live2d") = (&m.model, m.renderer.as_str()) {
        let f = &model.file;
        let refs = live2d_refs(&read_named(f)?).map_err(|why| pack_err(format!("{f} {why}")))?;
        if !read_named(&refs.moc)?.starts_with(b"MOC3") {
            return Err(pack_err(format!("{} is not a .moc3 file", refs.moc)));
        }
        for t in &refs.textures {
            match png_dims(&read_named(t)?) {
                Some((w, h)) if w <= 4096 && h <= 4096 => {}
                Some((w, h)) => return Err(pack_err(format!("{t} is {w}x{h} (max 4096x4096)"))),
                None => return Err(pack_err(format!("{t} is not a PNG"))),
            }
        }
        for j in &refs.json {
            serde_json::from_slice::<serde::de::IgnoredAny>(&read_named(j)?)
                .map_err(|e| pack_err(format!("{j} is not valid JSON: {e}")))?;
        }
    } else if let Some(model) = &m.model {
        let f = &model.file;
        let info = glb_info(&read_named(f)?).map_err(|why| pack_err(format!("{f} {why}")))?;
        if info.vertices > MAX_MODEL_VERTICES {
            return Err(pack_err(format!(
                "{f} has {} vertices (max {MAX_MODEL_VERTICES})",
                info.vertices
            )));
        }
        if info.morph_vertices > MAX_MODEL_MORPH_VERTICES {
            return Err(pack_err(format!(
                "{f} has {} morph-target vertices (max {MAX_MODEL_MORPH_VERTICES})",
                info.morph_vertices
            )));
        }
        if info.images > MAX_MODEL_IMAGES {
            return Err(pack_err(format!(
                "{f} has {} images (max {MAX_MODEL_IMAGES})",
                info.images
            )));
        }
    }

    // Stage 5: audio. A failing sound is dropped, the pack stays visual-only for it.
    let mut warnings = Vec::new();
    let mut kept: BTreeMap<String, String> = BTreeMap::new();
    for (state, file) in &m.sounds {
        let checked = if names.contains(file) {
            check_wav(&stage.path.join(file))
        } else {
            Err("file missing (names are case-sensitive)".to_string())
        };
        match checked {
            Ok(()) => {
                kept.insert(state.clone(), file.clone());
            }
            Err(why) => warnings.push(format!("sound '{file}' for '{state}' dropped: {why}")),
        }
    }
    let keep_files: HashSet<&String> = kept.values().collect();
    for e in fs::read_dir(&stage.path)? {
        let e = e?;
        let n = e.file_name().to_string_lossy().into_owned();
        if n.to_ascii_lowercase().ends_with(".wav") && !keep_files.contains(&n) {
            fs::remove_file(e.path())?;
        }
    }
    m.sounds = kept;
    m.capabilities.has_voice = !m.sounds.is_empty();
    fs::write(stage.path.join(MANIFEST), serde_json::to_vec_pretty(&m)?)?;

    let row = PackRow {
        id: m.id.clone(),
        name: m.name.clone(),
        renderer: m.renderer.clone(),
        version: m.manifest_version,
        has_voice: m.capabilities.has_voice,
        installed_at: deskpal_core::validation::now_utc(),
    };
    if dest.exists() {
        fs::remove_dir_all(&dest)?;
    }
    fs::rename(&stage.path, &dest)?;
    stage.armed = false;
    if let Err(e) = db.write(|c| repo::insert_pack(c, &row)) {
        let _ = fs::remove_dir_all(&dest);
        return Err(e);
    }
    Ok(ImportReport {
        pack: row,
        warnings,
    })
}

/// Checks use, deletes the directory, then the row, so a failed dir removal leaves no orphan.
/// A dir without a row (e.g. after a backup restore) is removed too.
pub fn remove_pack(db: &Db, packs_dir: &Path, id: &str) -> Result<()> {
    if !is_plain_name(id) {
        return Err(StorageError::NotFound(format!("pack '{id}'")));
    }
    // Inside the write lock so a concurrent pack assignment cannot race the in-use check.
    db.write(|c| {
        repo::ensure_pack_unused(c, id)?;
        let has_row = repo::list_packs(c)?.iter().any(|p| p.id == id);
        let dir_existed = match fs::remove_dir_all(packs_dir.join(id)) {
            Ok(()) => true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => return Err(e.into()),
        };
        match (has_row, dir_existed) {
            (true, _) => repo::delete_pack(c, id),
            (false, true) => Ok(()),
            (false, false) => Err(StorageError::NotFound(format!("pack '{id}'"))),
        }
    })
}

/// Safe single-component name with an allowed extension.
fn entry_name<R: Read>(entry: &zip::read::ZipFile<'_, R>) -> Result<String> {
    let bad = |what: &str| pack_err(format!("{what}: {}", entry.name()));
    if entry.is_dir() {
        return Err(bad("directories are not allowed"));
    }
    let path = entry
        .enclosed_name()
        .ok_or_else(|| bad("unsafe entry path"))?;
    let mut comps = path.components();
    let (Some(Component::Normal(n)), None) = (comps.next(), comps.next()) else {
        return Err(bad("subdirectories are not allowed"));
    };
    let name = n.to_str().ok_or_else(|| bad("non-UTF-8 name"))?;
    let lower = name.to_ascii_lowercase();
    let ext_ok = lower == MANIFEST
        || [
            ".png", ".wav", ".txt", ".md", ".glb", ".vrm", ".moc3", ".json",
        ]
        .iter()
        .any(|e| lower.ends_with(e));
    if !is_plain_name(name) || !ext_ok {
        return Err(bad("file type or name not allowed"));
    }
    Ok(name.to_owned())
}

fn check_wav(path: &Path) -> std::result::Result<(), String> {
    let bytes = fs::read(path).map_err(|_| "file missing".to_string())?;
    if bytes.len() > MAX_WAV_BYTES {
        return Err("larger than 2 MB".into());
    }
    let ms = wav_duration_ms(&bytes).ok_or("not a canonical PCM WAV")?;
    // The duration comes from the header, so the declared data must really be there.
    // Safe: wav_duration_ms returned Some, so bytes.len() >= 44.
    let declared = u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as usize;
    if declared > bytes.len() - 44 {
        return Err("header data size exceeds file".into());
    }
    if ms > MAX_WAV_MS {
        return Err("longer than 15 s".into());
    }
    Ok(())
}
