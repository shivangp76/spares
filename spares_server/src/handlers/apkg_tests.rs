//! `POST /api/notes/import/apkg`, through the server's router with a login, and through the
//! router a browser runs on its own copy of the collection.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header::AUTHORIZATION;
use http_body_util::BodyExt;
use serde_json::Value;
use serde_json::json;
use spares_core::collection::CollectionPaths;
use tower::ServiceExt;

use crate::AppState;
use crate::host::open_collection;
use crate::host::tests::TempRoot;
use crate::host::tests::test_host;
use crate::route::create_local_router;
use crate::route::create_router;

const PACKAGE: &[u8] =
    include_bytes!("../../../spares_core/tests/fixtures/anki/everything_legacy.apkg");

async fn respond(router: &Router, request: Request<Body>) -> (StatusCode, Value) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, body)
}

/// A host with the account `me`, its router, and a token of `scope` for it
async fn host(scope: &str) -> (Router, String, Arc<crate::host::Host>, TempRoot) {
    let (host, root) = test_host().await;
    let router = create_router(
        Arc::new(AppState {
            host: Arc::clone(&host),
        }),
        None,
    );
    let request = Request::builder()
        .method("POST")
        .uri("/api/auth/token")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "user": "me", "password": "password1", "name": "test", "scope": scope })
                .to_string(),
        ))
        .unwrap();
    let (status, body) = respond(&router, request).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let token = format!("Bearer {}", body["token"].as_str().unwrap());
    (router, token, host, root)
}

fn import(token: Option<&str>, query: &str, body: &[u8]) -> Request<Body> {
    let mut request = Request::builder()
        .method("POST")
        .uri(format!("/api/notes/import/apkg{query}"));
    if let Some(token) = token {
        request = request.header(AUTHORIZATION, token);
    }
    request.body(Body::from(body.to_vec())).unwrap()
}

async fn note_count(host: &crate::host::Host) -> i64 {
    let collection = host.collection("me").await.unwrap();
    sqlx::query_scalar("SELECT COUNT(*) FROM note")
        .fetch_one(&collection.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_package_imports_through_the_server() {
    let (router, token, host, _root) = host("all").await;

    // A dry run changes nothing
    let (status, body) = respond(&router, import(Some(&token), "?dry_run=true", PACKAGE)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["note_count"], 11, "{body}");
    assert_eq!(note_count(&host).await, 0);

    // Without history, with a tag
    let (status, body) = respond(
        &router,
        import(
            Some(&token),
            "?with_history=false&tag=from%3A%3Aanki",
            PACKAGE,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        (&body["note_count"], &body["review_count"]),
        (&json!(11), &json!(0)),
        "{body}"
    );
    assert_eq!(body["event_ids"].as_array().unwrap().len(), 1, "{body}");
    // The notes the server renders after it
    assert_eq!(body["note_ids"].as_array().unwrap().len(), 11, "{body}");
    assert_eq!(note_count(&host).await, 11);
    let collection = host.collection("me").await.unwrap();
    let tagged: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM note_tag nt JOIN tag t ON t.id = nt.tag_id WHERE t.name = 'from:anki'",
    )
    .fetch_one(&collection.db)
    .await
    .unwrap();
    assert_eq!(tagged, 11);

    // Again: the notes are there already
    let (status, body) = respond(&router, import(Some(&token), "", PACKAGE)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        (&body["note_count"], &body["duplicate_notes"]),
        (&json!(0), &json!(11)),
        "{body}"
    );
}

#[tokio::test]
async fn a_collection_brings_its_settings_through_the_server() {
    const COLLECTION: &[u8] =
        include_bytes!("../../../spares_core/tests/fixtures/anki/settings.colpkg");
    let (router, token, _host, _root) = host("all").await;
    let day_starts_at = async || {
        let request = Request::builder()
            .uri("/api/settings")
            .header(AUTHORIZATION, &token)
            .body(Body::empty())
            .unwrap();
        let (_, body) = respond(&router, request).await;
        body["values"]["day_starts_at"].clone()
    };
    // A preview lists them, and leaves them
    let preview = import(Some(&token), "?collection=true&dry_run=true", COLLECTION);
    let (status, body) = respond(&router, preview).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let set = body["settings_set"].as_array().unwrap();
    assert!(set.contains(&json!("day_starts_at = 5")), "{body}");
    assert_eq!(day_starts_at().await, 4);

    // Notes alone, then the settings of the same package
    let query = "?collection=true&with_settings=false";
    let (_, body) = respond(&router, import(Some(&token), query, COLLECTION)).await;
    assert_eq!(body["note_count"], 7, "{body}");
    assert_eq!(day_starts_at().await, 4);
    let (_, body) = respond(
        &router,
        import(Some(&token), "?collection=true", COLLECTION),
    )
    .await;
    assert_eq!(body["note_count"], 0, "{body}");
    assert_eq!(day_starts_at().await, 5);
}

#[tokio::test]
async fn a_bad_package_says_what_is_wrong() {
    let (router, token, host, _root) = host("all").await;
    let (status, body) = respond(&router, import(Some(&token), "", b"not a zip")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body["message"].as_str().unwrap().contains("zip"), "{body}");
    assert_eq!(note_count(&host).await, 0);
}

#[tokio::test]
async fn a_package_needs_a_token_that_may_write() {
    let (router, token, host, _root) = host("read").await;
    let (status, body) = respond(&router, import(Some(&token), "", PACKAGE)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let (status, _) = respond(&router, import(None, "", PACKAGE)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(note_count(&host).await, 0);
}

#[tokio::test]
async fn a_device_copy_sends_packages_to_the_server() {
    let root = std::env::temp_dir().join(format!(
        "spares-apkg-device-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
    ));
    let collection = open_collection("device", CollectionPaths::in_dir(&root), 1)
        .await
        .unwrap();
    let _root = TempRoot(root);
    let router = create_local_router(Arc::clone(&collection));
    let (status, body) = respond(&router, import(None, "", PACKAGE)).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert_eq!(body["needs_server"], true, "{body}");
}
