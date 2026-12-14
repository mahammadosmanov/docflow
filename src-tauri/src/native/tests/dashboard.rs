use super::*;

const CODE: &str = "AZE-SUN-INT-QMS-RFI-MEC-0112";

fn query(backend: &NativeBackend, root: &Path) -> Value {
    let method = serde_json::from_value(json!("rfi/dashboard")).unwrap();
    let selection = backend
        .register_selected_paths("rfi.dashboard", "root", vec![root.to_owned()])
        .unwrap()
        .remove(0);
    backend
        .dispatch(method, json!({"selectionId":selection.selection_id}))
        .unwrap()
}

#[test]
fn dashboard_reports_only_exact_evidence_and_byte_duplicates() {
    let temp = tempfile::tempdir().unwrap();
    let backend = test_backend(&temp);
    let root = temp.path().join("system");
    let folder = root.join(CODE);
    fs::create_dir_all(&folder).unwrap();
    for (file, bytes) in [
        ("Original.pdf", "aaaa"),
        ("Signed.pdf", "bbbb"),
        ("reply.eml", "cccc"),
        ("Sketch.pdf", "aaaa"),
    ] {
        fs::write(folder.join(file), bytes).unwrap();
    }
    for stem in [
        CODE.to_lowercase(),
        CODE.replace("0112", "5"),
        format!("{CODE}5"),
        CODE.replace("MEC", "CLV"),
        format!("Â{CODE}"),
    ] {
        fs::write(root.join(format!("{stem}.pdf")), b"aaaa").unwrap();
    }
    let result = query(&backend, &root);
    assert_eq!(result["partial"], true);
    let rows = result["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["code"], CODE);
    assert_eq!(rows[0]["incomplete"], false);
    let files = rows[0]["files"].as_array().unwrap();
    assert_eq!(files.len(), 4);
    assert_eq!(files[0]["duplicateGroup"], 1);
    assert_eq!(files[1]["duplicateGroup"], Value::Null);
    assert_eq!(files[2]["duplicateGroup"], 1);
    assert_eq!(fs::read(folder.join("Original.pdf")).unwrap(), b"aaaa");
}

#[test]
fn dashboard_does_not_assign_malformed_rfi_names_from_parent_folder() {
    let temp = tempfile::tempdir().unwrap();
    let backend = test_backend(&temp);
    let folder = temp.path().join(CODE);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("Original.pdf"), b"original").unwrap();
    fs::write(folder.join("Signed.pdf"), b"signed").unwrap();
    fs::write(folder.join("reply.eml"), b"mail").unwrap();
    fs::write(folder.join("Sketch.pdf"), b"sketch").unwrap();

    for name in [
        format!("prefix-{CODE}.pdf"),
        CODE.replace("MEC", "mec") + ".pdf",
        format!("{CODE}-extra.pdf"),
        "MEC_0112.pdf".to_owned(),
        "AZE-SUN-INT-QMS-RFI-MEC-0112-0113.pdf".to_owned(),
    ] {
        fs::write(folder.join(name), b"malformed").unwrap();
    }

    let result = query(&backend, &folder);
    assert_eq!(result["partial"], true);
    let row = &result["rows"][0];
    assert_eq!(row["code"], CODE);
    assert_eq!(row["files"].as_array().unwrap().len(), 4);
    assert_eq!(row["incomplete"], false);
}

#[test]
fn dashboard_requires_scoped_authenticated_folder_and_rejects_path_payloads() {
    let temp = tempfile::tempdir().unwrap();
    let backend = test_backend(&temp);
    let select = |operation, field| {
        backend
            .register_selected_paths(operation, field, vec![temp.path().to_owned()])
            .unwrap()
            .remove(0)
            .selection_id
    };
    let invoke = |params| backend.dispatch(BackendMethod::RfiDashboard, params);
    let foreign = select("files.batch_print", "rfi_system_root");
    assert!(invoke(json!({"selectionId":foreign})).is_err());
    let id = select("rfi.dashboard", "root");
    assert!(invoke(json!({"selectionId":id,"root":"/"})).is_err());
    assert!(invoke(json!({"selectionId":id})).is_ok());
    let new_id = select("rfi.dashboard", "root");
    assert!(invoke(json!({"selectionId":id})).is_err());
    backend
        .dispatch(BackendMethod::AuthSignOut, json!({}))
        .unwrap();
    assert!(invoke(json!({"selectionId":new_id})).is_err());
}

#[test]
fn dashboard_recognizes_selected_code_folder_and_flags_conflicting_versions() {
    let temp = tempfile::tempdir().unwrap();
    let backend = test_backend(&temp);
    let dir = temp.path().join(CODE);
    for (sub, bytes) in [("a", ""), ("b", "aaa"), ("c", "bbb")] {
        fs::create_dir_all(dir.join(sub)).unwrap();
        fs::write(dir.join(sub).join("Signed.pdf"), bytes).unwrap();
    }
    fs::write(dir.join("not signed.pdf"), b"ccc").unwrap();
    let result = query(&backend, &dir);
    let row = &result["rows"][0];
    assert_eq!(row["code"], CODE);
    assert_eq!(row["conflict"], true);
    assert_eq!(row["incomplete"], true);
    assert_eq!(row["files"][0]["checked"], false);
    assert_eq!(row["files"][3]["stage"], "unknown");
}

#[test]
fn dashboard_skips_expensive_files_and_deep_paths() {
    let temp = tempfile::tempdir().unwrap();
    let backend = test_backend(&temp);
    let dir = temp.path().join("system");
    let deep = dir.join("sub/".repeat(13));
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join(format!("{CODE}.docx")), b"secret").unwrap();
    fs::File::create(dir.join(format!("{CODE}.pdf")))
        .unwrap()
        .set_len((32 << 20) + 1)
        .unwrap();
    let result = query(&backend, &dir);
    assert_eq!(result["partial"], true);
    let files = result["rows"][0]["files"].as_array().unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0]["checked"], false);
    assert!(files[0]["duplicateGroup"].is_null());
}

#[test]
fn dashboard_stops_at_the_global_entry_limit() {
    const ENTRY_LIMIT: usize = 10_000;
    let temp = tempfile::tempdir().unwrap();
    let backend = test_backend(&temp);
    let root = temp.path().join("system");
    fs::create_dir(&root).unwrap();
    for index in 0..=ENTRY_LIMIT {
        fs::File::create(root.join(format!("entry-{index}"))).unwrap();
    }

    let result = query(&backend, &root);
    assert_eq!(result["partial"], true);
    assert_eq!(result["visited"], ENTRY_LIMIT);
    assert_eq!(result["rows"], json!([]));
}

#[cfg(unix)]
#[test]
fn dashboard_never_follows_symlinks_or_substituted_roots() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let backend = test_backend(&temp);
    let dir = temp.path().join("system");
    let outside = temp.path().join("outside");
    fs::create_dir(&dir).unwrap();
    fs::create_dir(&outside).unwrap();
    let file = outside.join(format!("{CODE}.pdf"));
    fs::write(&file, b"unapproved").unwrap();
    symlink(&file, dir.join(format!("{CODE}.pdf"))).unwrap();
    symlink(&outside, dir.join("linked")).unwrap();
    assert!(
        backend
            .register_selected_paths("rfi.dashboard", "root", vec![dir.join("linked")])
            .is_err()
    );
    let id = backend
        .register_selected_paths("rfi.dashboard", "root", vec![dir.clone()])
        .unwrap()
        .remove(0)
        .selection_id;
    fs::rename(&dir, temp.path().join("moved")).unwrap();
    symlink(&outside, &dir).unwrap();
    let result = backend
        .dispatch(BackendMethod::RfiDashboard, json!({"selectionId":id}))
        .unwrap();
    assert_eq!(result["rows"], json!([]));
    assert_eq!(result["partial"], true);
}
