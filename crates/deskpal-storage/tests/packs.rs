use std::io::Write;
use std::path::Path;

use deskpal_storage::packs::{import_pack, remove_pack};
use deskpal_storage::{repo, Db, StorageError};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;

fn setup() -> (TempDir, Db) {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("deskpal.db")).unwrap();
    (dir, db)
}

fn manifest(id: &str, edit: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
    let mut v = serde_json::json!({
        "manifest_version": 2, "id": id, "name": "My Pal", "renderer": "sprite",
        "sprite": {"image": "sheet.png", "frame_width": 128, "frame_height": 128, "columns": 4},
        "states": {"idle": {"row": 0, "frames": 4, "fps": 4, "loop": true},
                   "walk": {"row": 6, "frames": 4, "fps": 8, "loop": true}},
        "fallback_state": "idle",
        "anchor": {"x": 64, "y": 120}, "bubble_offset": {"x": 0, "y": -4},
        "floor_mode": "ground",
        "capabilities": {"can_walk": true, "has_expressions": false, "has_voice": false, "can_sit_on_window": false}
    });
    edit(&mut v);
    serde_json::to_vec(&v).unwrap()
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
    b.extend_from_slice(&13u32.to_be_bytes());
    b.extend_from_slice(b"IHDR");
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&h.to_be_bytes());
    b.extend_from_slice(&[8, 6, 0, 0, 0]);
    b
}

/// 44-byte header plus `actual` data bytes; `declared` goes in the header.
fn wav(byte_rate: u32, declared: u32, actual: usize) -> Vec<u8> {
    let mut b = b"RIFF".to_vec();
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&[1, 0, 1, 0]);
    b.extend_from_slice(&8000u32.to_le_bytes());
    b.extend_from_slice(&byte_rate.to_le_bytes());
    b.extend_from_slice(&[2, 0, 16, 0]);
    b.extend_from_slice(b"data");
    b.extend_from_slice(&declared.to_le_bytes());
    b.resize(44 + actual, 0);
    b
}

fn make_zip(dir: &Path, files: &[(&str, Vec<u8>)]) -> std::path::PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let path = dir.join(format!(
        "{}.zip",
        N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (n, bytes) in files {
        z.start_file(*n, opts).unwrap();
        z.write_all(bytes).unwrap();
    }
    z.finish().unwrap();
    path
}

fn no_staging(packs: &Path) {
    let left: Vec<_> = std::fs::read_dir(packs)
        .map(|d| d.flatten().map(|e| e.file_name()).collect())
        .unwrap_or_default();
    assert!(
        !left
            .iter()
            .any(|n| n.to_string_lossy().starts_with(".staging-")),
        "{left:?}"
    );
}

fn packs_count(db: &Db) -> usize {
    db.read(repo::list_packs).unwrap().len()
}

#[test]
fn import_valid_pack_installs() {
    let (d, db) = setup();
    let packs = d.path().join("packs");
    let z = make_zip(
        d.path(),
        &[
            (
                "manifest.json",
                manifest("my_pal", |v| {
                    v["sounds"] = serde_json::json!({"talk": "talk.wav"})
                }),
            ),
            ("sheet.png", png(512, 896)),
            ("talk.wav", wav(8000, 8000, 8000)),
        ],
    );
    let r = import_pack(&db, &packs, &z).unwrap();
    assert!(r.warnings.is_empty());
    assert!(r.pack.has_voice);
    assert!(packs.join("my_pal/manifest.json").exists());
    assert!(packs.join("my_pal/sheet.png").exists());
    assert!(packs.join("my_pal/talk.wav").exists());
    assert_eq!(packs_count(&db), 1);
    no_staging(&packs);
    remove_pack(&db, &packs, "my_pal").unwrap();
    assert!(!packs.join("my_pal").exists());
    assert_eq!(packs_count(&db), 0);
}

#[test]
fn tc_v2_imp_02_rejects_traversal_absolute_and_disallowed_ext() {
    let (d, db) = setup();
    let packs = d.path().join("packs");
    for bad in [
        "../evil.png",
        "/abs.png",
        "run.exe",
        "sub/a.png",
        "CON.png",
        "a:b.png",
    ] {
        let z = make_zip(
            d.path(),
            &[
                ("manifest.json", manifest("my_pal", |_| {})),
                (bad, b"x".to_vec()),
            ],
        );
        let e = import_pack(&db, &packs, &z).unwrap_err();
        assert!(matches!(e, StorageError::Pack(_)), "{bad}: {e:?}");
        assert!(!d.path().join("evil.png").exists());
        no_staging(&packs);
        std::fs::remove_file(z).unwrap();
    }
    assert_eq!(packs_count(&db), 0);
}

#[test]
fn tc_v2_imp_04_rejects_png_dim_mismatch() {
    let (d, db) = setup();
    let packs = d.path().join("packs");
    let z = make_zip(
        d.path(),
        &[
            ("manifest.json", manifest("my_pal", |_| {})),
            ("sheet.png", png(500, 896)),
        ],
    );
    match import_pack(&db, &packs, &z).unwrap_err() {
        StorageError::Pack(m) => assert!(m.contains("512x896"), "{m}"),
        e => panic!("{e:?}"),
    }
    no_staging(&packs);
    assert!(!packs.join("my_pal").exists());
}

#[test]
fn tc_v2_imp_06_drops_bad_audio() {
    let (d, db) = setup();
    let packs = d.path().join("packs");
    let m = manifest("my_pal", |v| {
        v["sounds"] =
            serde_json::json!({"talk": "talk.wav", "alert": "alert.wav", "happy": "lie.wav"});
        v["capabilities"]["has_voice"] = true.into();
    });
    let z = make_zip(
        d.path(),
        &[
            ("manifest.json", m),
            ("sheet.png", png(512, 896)),
            ("talk.wav", wav(8000, 160_000, 160_000)),
            ("alert.wav", wav(1_000_000, 2_100_000, 2_100_000)),
            ("lie.wav", wav(8000, 8000, 10)),
        ],
    );
    let r = import_pack(&db, &packs, &z).unwrap();
    assert!(!r.pack.has_voice);
    assert_eq!(r.warnings.len(), 3, "{:?}", r.warnings);
    for f in ["talk.wav", "alert.wav", "lie.wav"] {
        assert!(!packs.join("my_pal").join(f).exists(), "{f}");
    }
    let installed: serde_json::Value =
        serde_json::from_slice(&std::fs::read(packs.join("my_pal/manifest.json")).unwrap())
            .unwrap();
    assert!(installed.get("sounds").is_none());
    assert_eq!(installed["capabilities"]["has_voice"], false);
}

#[test]
fn import_rejects_zip_bomb() {
    let (d, db) = setup();
    let packs = d.path().join("packs");
    let z = make_zip(
        d.path(),
        &[
            ("manifest.json", manifest("my_pal", |_| {})),
            ("sheet.png", vec![0u8; 60 * 1024 * 1024]),
        ],
    );
    assert!(matches!(
        import_pack(&db, &packs, &z).unwrap_err(),
        StorageError::Pack(_)
    ));
    no_staging(&packs);
    // Many sub-limit files still hit the 50 MB total cap.
    let files: Vec<(String, Vec<u8>)> = (0..4)
        .map(|i| (format!("f{i}.txt"), vec![0u8; 15 * 1024 * 1024]))
        .collect();
    let refs: Vec<(&str, Vec<u8>)> = files.iter().map(|(n, b)| (n.as_str(), b.clone())).collect();
    let z2 = make_zip(d.path(), &refs);
    assert!(matches!(
        import_pack(&db, &packs, &z2).unwrap_err(),
        StorageError::Pack(_)
    ));
    no_staging(&packs);
}

#[test]
fn import_rejects_existing_id() {
    let (d, db) = setup();
    let packs = d.path().join("packs");
    let good = |id: &str| {
        make_zip(
            d.path(),
            &[
                ("manifest.json", manifest(id, |_| {})),
                ("sheet.png", png(512, 896)),
            ],
        )
    };
    import_pack(&db, &packs, &good("my_pal")).unwrap();
    let before = std::fs::read(packs.join("my_pal/manifest.json")).unwrap();
    for id in ["my_pal", "pal_classic"] {
        let e = import_pack(&db, &packs, &good(id)).unwrap_err();
        assert!(matches!(e, StorageError::Conflict(_)), "{id}: {e:?}");
    }
    assert_eq!(
        std::fs::read(packs.join("my_pal/manifest.json")).unwrap(),
        before
    );
    assert_eq!(packs_count(&db), 1);
    no_staging(&packs);
}

fn glb(vertices: u64, images: usize) -> Vec<u8> {
    let json = serde_json::json!({
        "asset": {"version": "2.0"},
        "accessors": [{"count": vertices, "bufferView": 0, "type": "VEC3", "componentType": 5126}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}],
        "images": vec![serde_json::json!({}); images],
    })
    .to_string();
    let mut j = json.into_bytes();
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

fn model_manifest(renderer: &str, file: &str) -> Vec<u8> {
    manifest("my_pal", |v| {
        v.as_object_mut().unwrap().remove("sprite");
        v["renderer"] = renderer.into();
        v["model"] = serde_json::json!({"file": file, "width": 64, "height": 64});
        v["states"] = serde_json::json!({"idle": {"loop": true}});
    })
}

fn pack_msg(e: StorageError) -> String {
    match e {
        StorageError::Pack(m) => m,
        other => panic!("expected Pack error, got {other:?}"),
    }
}

#[test]
fn import_gltf_pack_ok() {
    let (d, db) = setup();
    let packs = d.path().join("packs");
    let z = make_zip(
        d.path(),
        &[
            ("manifest.json", model_manifest("gltf", "buddy.glb")),
            ("buddy.glb", glb(30, 1)),
        ],
    );
    let r = import_pack(&db, &packs, &z).unwrap();
    assert_eq!(r.pack.renderer, "gltf");
    assert!(packs.join("my_pal").join("buddy.glb").exists());
}

#[test]
fn import_vrm_pack_ok() {
    let (d, db) = setup();
    let packs = d.path().join("packs");
    let z = make_zip(
        d.path(),
        &[
            ("manifest.json", model_manifest("vrm", "a.vrm")),
            ("a.vrm", glb(30, 1)),
        ],
    );
    assert_eq!(import_pack(&db, &packs, &z).unwrap().pack.renderer, "vrm");
}

#[test]
fn import_gltf_missing_model_rejected() {
    let (d, db) = setup();
    let packs = d.path().join("packs");
    let z = make_zip(
        d.path(),
        &[
            ("manifest.json", model_manifest("gltf", "buddy.glb")),
            ("thumb.png", png(8, 8)),
        ],
    );
    let m = pack_msg(import_pack(&db, &packs, &z).unwrap_err());
    assert!(m.contains("missing (names are case-sensitive)"), "{m}");
    no_staging(&packs);
}

#[test]
fn import_model_over_budget_rejected() {
    let (d, db) = setup();
    let packs = d.path().join("packs");
    let z = make_zip(
        d.path(),
        &[
            ("manifest.json", model_manifest("gltf", "buddy.glb")),
            ("buddy.glb", glb(150_001, 1)),
        ],
    );
    let m = pack_msg(import_pack(&db, &packs, &z).unwrap_err());
    assert!(m.contains("150000"), "{m}");
    no_staging(&packs);
}

#[test]
fn import_model_not_glb_rejected() {
    let (d, db) = setup();
    let packs = d.path().join("packs");
    let z = make_zip(
        d.path(),
        &[
            ("manifest.json", model_manifest("gltf", "x.glb")),
            ("x.glb", png(8, 8)),
        ],
    );
    let m = pack_msg(import_pack(&db, &packs, &z).unwrap_err());
    assert!(m.contains("x.glb is not a valid GLB v2 file"), "{m}");
    no_staging(&packs);
}

#[test]
fn import_gltf_with_png_thumbnail_ok() {
    let (d, db) = setup();
    let packs = d.path().join("packs");
    let z = make_zip(
        d.path(),
        &[
            ("manifest.json", model_manifest("gltf", "buddy.glb")),
            ("buddy.glb", glb(30, 1)),
            ("thumb.png", png(8, 8)),
        ],
    );
    import_pack(&db, &packs, &z).unwrap();
}

#[test]
fn import_case_mismatch_sound_dropped() {
    let (d, db) = setup();
    let packs = d.path().join("packs");
    let m = manifest("my_pal", |v| {
        v["sounds"] = serde_json::json!({"talk": "talk.wav"})
    });
    let z = make_zip(
        d.path(),
        &[
            ("manifest.json", m),
            ("sheet.png", png(512, 896)),
            ("Talk.wav", wav(8000, 8000, 8000)),
        ],
    );
    let r = import_pack(&db, &packs, &z).unwrap();
    assert!(!r.pack.has_voice);
    assert_eq!(r.warnings.len(), 1);
    let installed: serde_json::Value =
        serde_json::from_slice(&std::fs::read(packs.join("my_pal/manifest.json")).unwrap())
            .unwrap();
    assert!(installed.get("sounds").is_none());
    assert!(!std::fs::read_dir(packs.join("my_pal")).unwrap().any(|e| e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .to_lowercase()
        == "talk.wav"));
}

#[test]
fn import_case_mismatch_sprite_rejected() {
    let (d, db) = setup();
    let packs = d.path().join("packs");
    let z = make_zip(
        d.path(),
        &[
            ("manifest.json", manifest("my_pal", |_| {})),
            ("Sheet.png", png(512, 896)),
        ],
    );
    assert!(matches!(
        import_pack(&db, &packs, &z).unwrap_err(),
        StorageError::Pack(_)
    ));
    no_staging(&packs);
}

#[test]
fn import_replaces_orphan_dir() {
    let (d, db) = setup();
    let packs = d.path().join("packs");
    std::fs::create_dir_all(packs.join("my_pal")).unwrap();
    std::fs::write(packs.join("my_pal/junk.txt"), b"x").unwrap();
    let z = make_zip(
        d.path(),
        &[
            ("manifest.json", manifest("my_pal", |_| {})),
            ("sheet.png", png(512, 896)),
        ],
    );
    import_pack(&db, &packs, &z).unwrap();
    assert!(!packs.join("my_pal/junk.txt").exists());
    assert!(packs.join("my_pal/manifest.json").exists());
    assert_eq!(packs_count(&db), 1);
}

#[test]
fn remove_pack_orphan_dir_removed() {
    let (d, db) = setup();
    let packs = d.path().join("packs");
    std::fs::create_dir_all(packs.join("my_pal")).unwrap();
    remove_pack(&db, &packs, "my_pal").unwrap();
    assert!(!packs.join("my_pal").exists());
    let e = remove_pack(&db, &packs, "my_pal").unwrap_err();
    assert!(matches!(e, StorageError::NotFound(_)), "{e:?}");
}

#[test]
fn remove_pack_invalid_id_not_found() {
    let (d, db) = setup();
    let e = remove_pack(&db, &d.path().join("packs"), "../x").unwrap_err();
    assert!(matches!(e, StorageError::NotFound(_)), "{e:?}");
}

fn live2d_files(model3: &str) -> Vec<(&'static str, Vec<u8>)> {
    vec![
        (
            "manifest.json",
            model_manifest("live2d", "hiyori.model3.json"),
        ),
        ("hiyori.model3.json", model3.as_bytes().to_vec()),
        ("hiyori.moc3", b"MOC3\x04rest".to_vec()),
        ("t0.png", png(64, 64)),
        ("idle.motion3.json", b"{\"Version\":3}".to_vec()),
    ]
}

const MODEL3: &str = r#"{"Version":3,"FileReferences":{"Moc":"hiyori.moc3","Textures":["t0.png"],
    "Motions":{"Idle":[{"File":"idle.motion3.json"}]}}}"#;

#[test]
fn import_live2d_pack_ok() {
    let (d, db) = setup();
    let packs = d.path().join("packs");
    let z = make_zip(d.path(), &live2d_files(MODEL3));
    let r = import_pack(&db, &packs, &z).unwrap();
    assert_eq!(r.pack.renderer, "live2d");
    assert!(packs.join("my_pal").join("hiyori.moc3").exists());
}

#[test]
fn import_live2d_rejects_bad_moc_and_missing_refs() {
    let (d, db) = setup();
    let packs = d.path().join("packs");
    let mut files = live2d_files(MODEL3);
    files[2].1 = b"NOPE".to_vec();
    let m = pack_msg(import_pack(&db, &packs, &make_zip(d.path(), &files)).unwrap_err());
    assert!(m.contains("hiyori.moc3 is not a .moc3 file"), "{m}");

    let mut files = live2d_files(MODEL3);
    files.pop(); // motion referenced by the model3.json is not in the zip
    let m = pack_msg(import_pack(&db, &packs, &make_zip(d.path(), &files)).unwrap_err());
    assert!(m.contains("idle.motion3.json missing"), "{m}");

    let sub = MODEL3.replace("\"t0.png\"", "\"tex/t0.png\"");
    let m =
        pack_msg(import_pack(&db, &packs, &make_zip(d.path(), &live2d_files(&sub))).unwrap_err());
    assert!(m.contains("tex/t0.png"), "{m}");
    no_staging(&packs);
    assert_eq!(packs_count(&db), 0);
}
