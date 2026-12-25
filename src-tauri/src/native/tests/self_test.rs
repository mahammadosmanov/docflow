use super::*;
use crate::self_test::{SelfTestReport, load, save};

fn admin_backend(
    temporary: &tempfile::TempDir,
    is_admin: bool,
    uploads: impl IntoIterator<Item = Result<HttpResponse, HttpError>>,
) -> NativeBackend {
    let [session, _] = auth_responses("owner");
    let user = Ok(HttpResponse::from_json(
        200,
        &json!([{
            "id": "owner",
            "email": "user@example.com",
            "allowed": true,
            "is_admin": is_admin
        }]),
    ));
    test_backend_with_responses(
        temporary,
        [session, user].into_iter().chain(uploads).collect(),
    )
}

fn saved_report(temporary: &tempfile::TempDir) -> PathBuf {
    let path = temporary.path().join("self-test.json");
    save(
        &path,
        &SelfTestReport {
            schema: 1,
            run_id: "run-1".to_string(),
            version: "1.0.0".to_string(),
            os: "windows".to_string(),
            arch: "x86_64".to_string(),
            started_at: "2026-12-25T00:00:00Z".to_string(),
            checks: Vec::new(),
            uploaded: false,
        },
    )
    .unwrap();
    path
}

fn submit(run_id: &str) -> Value {
    json!({
        "runId": run_id,
        "screen": {"imageShown": true, "width": 1080, "height": 760, "scale": 1.25}
    })
}

fn stored() -> Result<HttpResponse, HttpError> {
    Ok(HttpResponse::from_json(201, &json!(null)))
}

#[test]
fn only_an_admin_can_start_or_send_the_release_test() {
    let temporary = tempfile::tempdir().unwrap();
    let backend = admin_backend(&temporary, false, []);
    for result in [
        backend.self_test_status(json!({})),
        backend.run_self_test(json!({}), |_| {}),
        backend.submit_self_test(submit("run-1")),
    ] {
        assert_eq!(result.unwrap_err().code, "permission_denied");
    }
}

#[test]
fn a_report_is_completed_by_its_own_run_and_sent_once() {
    let temporary = tempfile::tempdir().unwrap();
    let path = saved_report(&temporary);
    let backend = admin_backend(&temporary, true, [stored()]);
    assert_eq!(
        backend.submit_self_test(submit("other")).unwrap_err().code,
        BackendError::invalid_params().code
    );
    let state = backend.submit_self_test(submit("run-1")).unwrap();
    assert_eq!(state["report"]["uploaded"], true);
    assert_eq!(
        state["report"]["checks"][0]["detail"],
        "image=true size=1080x760 scale=1.25"
    );
    // No response is left, so another upload would fail and clear nothing.
    let again = backend.submit_self_test(submit("run-1")).unwrap();
    assert_eq!(again["report"]["checks"].as_array().unwrap().len(), 1);
    assert!(load(&path).unwrap().uploaded);
}

#[test]
fn an_unsent_report_is_kept_and_sent_later() {
    let temporary = tempfile::tempdir().unwrap();
    let path = saved_report(&temporary);
    let backend = admin_backend(
        &temporary,
        true,
        [Err(HttpError::InvalidResponse), stored()],
    );
    let state = backend.submit_self_test(submit("run-1")).unwrap();
    assert_eq!(state["report"]["uploaded"], false);
    assert!(!load(&path).unwrap().uploaded);
    let state = backend.self_test_status(json!({})).unwrap();
    assert_eq!(state["report"]["uploaded"], true);
    assert_eq!(state["running"], false);
}
