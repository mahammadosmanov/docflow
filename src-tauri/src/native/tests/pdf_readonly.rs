use super::*;

fn synthetic_pdf() -> Vec<u8> {
    let objects: [&[u8]; 5] = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Rotate 90 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>",
    ];
    let mut bytes = b"%PDF-1.4\n".to_vec();
    let mut offsets = vec![0usize];
    for (index, object) in objects.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        bytes.extend_from_slice(object);
        bytes.extend_from_slice(b"\nendobj\n");
    }
    let xref = bytes.len();
    bytes.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
    for offset in offsets.iter().skip(1) {
        bytes.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    bytes.extend_from_slice(
        format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    bytes
}

#[test]
fn pdf_inspect_reads_selected_pdf_without_changing_source_bytes() {
    let temporary = tempfile::tempdir().unwrap();
    let backend = test_backend(&temporary);
    let source = temporary.path().join("synthetic.pdf");
    let original_bytes = synthetic_pdf();
    fs::write(&source, &original_bytes).unwrap();

    let selection = backend
        .register_selected_paths("pdf.inspect", "source", vec![source.clone()])
        .unwrap()
        .remove(0);
    let response = backend
        .dispatch(
            BackendMethod::PdfInspect,
            json!({"selectionId": selection.selection_id, "range": "1,3"}),
        )
        .unwrap();

    assert_eq!(response["pageCount"], 3);
    assert_eq!(response["pages"][0], json!({"number": 1, "rotation": 0}));
    assert_eq!(response["pages"][1], json!({"number": 2, "rotation": 90}));
    assert_eq!(response["pages"][2], json!({"number": 3, "rotation": 0}));
    assert_eq!(response["rangeValid"], true);
    assert_eq!(response["selectedCount"], 2);
    assert_eq!(fs::read(source).unwrap(), original_bytes);
}

#[test]
fn pdf_inspect_reports_invalid_range_and_rejects_unselected_or_wrong_grant_paths() {
    let temporary = tempfile::tempdir().unwrap();
    let backend = test_backend(&temporary);
    let source = temporary.path().join("synthetic.pdf");
    fs::write(&source, synthetic_pdf()).unwrap();

    let selection = backend
        .register_selected_paths("pdf.inspect", "source", vec![source.clone()])
        .unwrap()
        .remove(0);
    let invalid_range = backend
        .dispatch(
            BackendMethod::PdfInspect,
            json!({"selectionId": selection.selection_id, "range": "1-4"}),
        )
        .unwrap();
    assert_eq!(invalid_range["rangeValid"], false);
    assert!(invalid_range["selectedCount"].is_null());

    let arbitrary_path = backend.dispatch(
        BackendMethod::PdfInspect,
        json!({"path": source, "range": "1"}),
    );
    assert!(
        arbitrary_path.is_err(),
        "arbitrary path must not be accepted"
    );

    let caller = backend.caller_identity().unwrap();
    let wrong_grant = backend
        .selections
        .issue(&caller, "pdf.other", "source", &source, SelectionKind::File)
        .unwrap();
    let rejected = backend.dispatch(
        BackendMethod::PdfInspect,
        json!({"selectionId": wrong_grant.selection_id, "range": "1"}),
    );
    assert!(
        rejected.is_err(),
        "a grant for another operation must be rejected"
    );
}

#[test]
fn pdf_inspect_rejects_path_substitution_after_selection() {
    let temporary = tempfile::tempdir().unwrap();
    let backend = test_backend(&temporary);
    let source = temporary.path().join("selected.pdf");
    fs::write(&source, synthetic_pdf()).unwrap();
    let selection = backend
        .register_selected_paths("pdf.inspect", "source", vec![source.clone()])
        .unwrap()
        .remove(0);
    let replacement = temporary.path().join("replacement.pdf");
    fs::write(&replacement, b"not a PDF").unwrap();
    fs::rename(&source, temporary.path().join("original.pdf")).unwrap();
    fs::rename(&replacement, &source).unwrap();

    assert!(
        backend
            .dispatch(
                BackendMethod::PdfInspect,
                json!({"selectionId": selection.selection_id, "range": "1"}),
            )
            .is_err()
    );
}

#[test]
fn pdf_inspection_reads_the_opened_handle_after_path_substitution() {
    use std::io::Read;

    let temporary = tempfile::tempdir().unwrap();
    let source = temporary.path().join("selected.pdf");
    let original = synthetic_pdf();
    fs::write(&source, &original).unwrap();
    let root = crate::cap_fs::CapabilityRoot::open_with_access(
        temporary.path(),
        crate::cap_fs::DirectoryAccess::ReadOnly,
    )
    .unwrap();
    let mut handle = root
        .authorize(&source)
        .unwrap()
        .anchor()
        .unwrap()
        .open_read()
        .unwrap();
    fs::rename(&source, temporary.path().join("moved.pdf")).unwrap();
    fs::write(&source, b"not a PDF").unwrap();

    let mut bytes = Vec::new();
    handle.read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, original);
    assert_eq!(crate::pdf::inspect_file(&mut handle).unwrap().page_count, 3);
}

#[test]
fn pdf_inspection_rejects_oversized_selection_and_range_inputs() {
    let temporary = tempfile::tempdir().unwrap();
    let backend = test_backend(&temporary);
    for params in [
        json!({"selectionId": "x".repeat(4096), "range": "1"}),
        json!({"selectionId": "00000000-0000-4000-8000-000000000000", "range": "1".repeat(4096)}),
    ] {
        assert!(backend.dispatch(BackendMethod::PdfInspect, params).is_err());
    }
}

#[test]
fn review_page_preview_accepts_only_a_listed_review_item() {
    let temporary = tempfile::tempdir().unwrap();
    let backend = test_backend(&temporary);
    let source = temporary.path().join("scan.pdf");
    let bytes = synthetic_pdf();
    fs::write(&source, &bytes).unwrap();
    let caller = backend.caller_identity().unwrap();
    let issue = |operation: &str, parameter: &str| {
        backend
            .selections
            .issue(&caller, operation, parameter, &source, SelectionKind::File)
            .unwrap()
            .selection_id
    };
    let preview = |params| backend.dispatch(BackendMethod::EngineReviewPagePreview, params);

    assert!(preview(json!({"path": source})).is_err());
    assert!(preview(json!({"itemId": issue("pdf.inspect", "source")})).is_err());
    let item = issue("rfi.review", "item");
    assert!(preview(json!({"itemId": item, "path": source})).is_err());

    let result = preview(json!({"itemId": item}));
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    assert!(
        result.unwrap()["image"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,")
    );
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    assert!(result.is_err());
    assert_eq!(fs::read(&source).unwrap(), bytes);

    fs::write(&source, b"not a PDF").unwrap();
    assert!(preview(json!({"itemId": item})).is_err());
}

#[cfg(unix)]
#[test]
fn review_page_preview_does_not_follow_a_substituted_link() {
    let temporary = tempfile::tempdir().unwrap();
    let backend = test_backend(&temporary);
    let source = temporary.path().join("scan.pdf");
    let secret = temporary.path().join("secret.pdf");
    fs::write(&source, synthetic_pdf()).unwrap();
    fs::write(&secret, synthetic_pdf()).unwrap();
    let caller = backend.caller_identity().unwrap();
    let item = backend
        .selections
        .issue(&caller, "rfi.review", "item", &source, SelectionKind::File)
        .unwrap()
        .selection_id;
    fs::remove_file(&source).unwrap();
    std::os::unix::fs::symlink(&secret, &source).unwrap();
    assert!(
        backend
            .dispatch(
                BackendMethod::EngineReviewPagePreview,
                json!({"itemId": item})
            )
            .is_err()
    );
}
