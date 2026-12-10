//! `pack` URI scheme: serves installed pack files read-only from the packs dir
//! (`http://pack.localhost/<id>/<file>` on Windows, `pack://localhost/...` elsewhere).

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use deskpal_core::pack::{is_plain_name, is_valid_pack_id};
use tauri::http::{header, Request, Response, StatusCode};
use tauri::{Manager, Runtime, UriSchemeContext};

use crate::AppState;

/// Maps `/<id>/<file>` to a path inside `packs_dir`, or `None` if anything is off.
/// Validates before joining; nothing is canonicalized.
fn resolve(packs_dir: &Path, uri_path: &str) -> Option<(PathBuf, &'static str)> {
    let mut parts = uri_path.strip_prefix('/')?.split('/');
    let (Some(id), Some(file), None) = (parts.next(), parts.next(), parts.next()) else {
        return None;
    };
    // Staging dirs (`.staging-*`) fail the id check, so they are never served.
    if !is_valid_pack_id(id) || !is_plain_name(file) {
        return None;
    }
    let lower = file.to_ascii_lowercase();
    let mime = if lower.ends_with(".json") {
        "application/json"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".wav") {
        "audio/wav"
    } else if lower.ends_with(".glb") || lower.ends_with(".vrm") {
        "model/gltf-binary"
    } else if lower.ends_with(".moc3") {
        "application/octet-stream"
    } else {
        return None;
    };
    Some((packs_dir.join(id).join(file), mime))
}

/// Path of the user-supplied Live2D Cubism Core. Proprietary, so never bundled: the user
/// downloads it from Live2D and drops it here. It sits beside `packs/`, so no pack can supply it.
pub const LIVE2D_CORE_FILE: &str = "live2dcubismcore.min.js";

pub fn live2d_core_path(packs_dir: &Path) -> PathBuf {
    packs_dir
        .parent()
        .unwrap_or(packs_dir)
        .join("live2d")
        .join(LIVE2D_CORE_FILE)
}

fn not_found() -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(StatusCode::NOT_FOUND)
        .body(Cow::Borrowed(&[][..]))
        .unwrap()
}

pub fn handle<R: Runtime>(
    ctx: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
) -> Response<Cow<'static, [u8]>> {
    let Some(state) = ctx.app_handle().try_state::<AppState>() else {
        return not_found();
    };
    if request.uri().path() == format!("/{LIVE2D_CORE_FILE}") {
        return match std::fs::read(live2d_core_path(&state.packs_dir)) {
            Ok(bytes) => ok_response("text/javascript", bytes),
            Err(_) => not_found(),
        };
    }
    let Some((path, mime)) = resolve(&state.packs_dir, request.uri().path()) else {
        return not_found();
    };
    match std::fs::read(&path) {
        Ok(bytes) => ok_response(mime, bytes),
        Err(_) => not_found(),
    }
}

/// ACAO `*` lets the overlay `crossOrigin="anonymous"` image stay untainted for hit-mask reads.
fn ok_response(mime: &str, bytes: Vec<u8>) -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        // script-src allows this origin for the Live2D core; nosniff stops pack JSON/PNG running as script.
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Cow::Owned(bytes))
        .unwrap_or_else(|_| not_found())
}

/// Removes `.staging-*` dirs left behind by a crash mid-import.
pub fn clean_staging(packs_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(packs_dir) else {
        return;
    };
    for e in entries.flatten() {
        if e.file_name().to_string_lossy().starts_with(".staging-") {
            match std::fs::remove_dir_all(e.path()) {
                Ok(()) => {
                    tracing::info!(path = %e.path().display(), "removed leftover pack staging dir")
                }
                Err(err) => {
                    tracing::warn!(path = %e.path().display(), error = %err, "could not remove pack staging dir")
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_only_plain_allowlisted_paths() {
        let d = Path::new("packs");
        assert_eq!(
            resolve(d, "/cat/sheet.png"),
            Some((d.join("cat").join("sheet.png"), "image/png"))
        );
        assert_eq!(
            resolve(d, "/cat/manifest.json").unwrap().1,
            "application/json"
        );
        assert_eq!(resolve(d, "/cat/m.vrm").unwrap().1, "model/gltf-binary");
        assert_eq!(resolve(d, "/cat/m.GLB").unwrap().1, "model/gltf-binary");
        assert_eq!(
            resolve(d, "/cat/a.moc3").unwrap().1,
            "application/octet-stream"
        );
        assert_eq!(
            resolve(d, "/cat/idle.motion3.json").unwrap().1,
            "application/json"
        );
        // The core is only served by its dedicated root route, never from a pack.
        assert_eq!(resolve(d, "/cat/live2dcubismcore.min.js"), None);
        assert_eq!(
            live2d_core_path(Path::new("data/packs")),
            Path::new("data").join("live2d").join(LIVE2D_CORE_FILE)
        );
        for bad in [
            "/cat",
            "/cat/",
            "cat/a.png",
            "/cat/sub/a.png",
            "/../a.png",
            "/cat/../x.png",
            "/cat/..",
            "/.staging-1/a.png",
            "/CAT/a.png",
            "/ab/a.png",
            "/cat/a.svg",
            "/cat/notes.txt",
            "/cat/a.png\\x",
            "/cat/CON.png",
        ] {
            assert_eq!(resolve(d, bad), None, "{bad}");
        }
    }

    #[test]
    fn success_response_allows_cors() {
        let r = ok_response("image/png", vec![1]);
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(r.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN], "*");
        assert_eq!(r.headers()[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    }

    #[test]
    fn clean_staging_removes_only_staging_dirs() {
        let d = std::env::temp_dir().join(format!(
            "deskpal_stg_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join(".staging-abc")).unwrap();
        std::fs::create_dir_all(d.join("cat")).unwrap();
        clean_staging(&d);
        assert!(!d.join(".staging-abc").exists());
        assert!(d.join("cat").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
