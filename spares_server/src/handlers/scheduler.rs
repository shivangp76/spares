use std::sync::Arc;

use axum::Json;
use axum::extract::Path;
use axum::extract::Query;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;
use spares_core::api::scheduler::apply_optimize_proposal;
use spares_core::api::scheduler::auto_optimize;
use spares_core::api::scheduler::auto_optimize_due;
use spares_core::api::scheduler::discard_optimize_proposal;
use spares_core::api::scheduler::dismiss_optimize_suggestion;
use spares_core::api::scheduler::get_scheduler_ratings;
use spares_core::api::scheduler::get_scheduler_states;
use spares_core::api::scheduler::optimize_scheduler;
use spares_core::api::scheduler::optimize_status;
use spares_core::api::scheduler::reschedule_preview;
use spares_core::api::scheduler::reschedule_scheduler;
use spares_core::api::scheduler::resolve_rating_from_score;
use spares_core::api::statistics::simulate_workload;
use spares_core::config::FittedAt;
use spares_core::schema::review::OptimizeRequest;
use spares_core::schema::review::OptimizeResponse;
use spares_core::schema::review::OptimizeStatusResponse;
use spares_core::schema::statistics::SimulateWorkloadRequest;

use crate::Coll;
use crate::handlers::error_to_response;

#[derive(Deserialize)]
pub(crate) struct ScoreQuery {
    pub score: f64,
}

/// The names of the schedulers, the default first. The web app checks the one it logs in with.
pub(crate) async fn list_schedulers_handler() -> impl IntoResponse {
    Json(spares_core::schedulers::scheduler_names())
}

pub(crate) async fn get_scheduler_ratings_handler(
    Path(name): Path<String>,
    Coll(_data): Coll,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let res = get_scheduler_ratings(name.as_str()).map_err(error_to_response)?;
    Ok(Json(res))
}

pub(crate) async fn get_scheduler_states_handler(
    Path(name): Path<String>,
    Coll(_data): Coll,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let res = get_scheduler_states(name.as_str()).map_err(error_to_response)?;
    Ok(Json(res))
}

pub(crate) async fn get_rating_from_score_handler(
    Path(name): Path<String>,
    Query(query): Query<ScoreQuery>,
    Coll(_data): Coll,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    if !query.score.is_finite() || !(0.0..=1.0).contains(&query.score) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"message": format!(
                "score must be a finite number in [0, 1], got {}",
                query.score
            )})),
        ));
    }
    let res = resolve_rating_from_score(name.as_str(), query.score).map_err(error_to_response)?;
    Ok(Json(res))
}

pub(crate) async fn optimize_scheduler_handler(
    Path(name): Path<String>,
    Coll(data): Coll,
    Json(body): Json<OptimizeRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let res = optimize_scheduler(&data.db, name.as_str(), body, Utc::now())
        .await
        .map_err(error_to_response)?;
    Ok(Json(res))
}

pub(crate) async fn simulate_workload_handler(
    Path(name): Path<String>,
    Coll(data): Coll,
    Json(body): Json<SimulateWorkloadRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let res = simulate_workload(&data.db, name.as_str(), body, Utc::now())
        .await
        .map_err(error_to_response)?;
    Ok(Json(res))
}

/// Whether optimizing again is worth it (see `optimize_status`). On a host that optimizes by
/// itself (`auto_optimize`), it also starts fitting the parameters in the background once that is
/// due, and the proposal shows in a later answer.
///
/// On a host with an upstream, the root's answer is taken into account (see [`upstream`]): its
/// proposal, whether it is optimizing, and whether it suggests optimizing (which it doesn't while
/// it fits by itself, or after a dismissal there). Without an answer, this host's own.
#[cfg(not(target_family = "wasm"))]
pub(crate) async fn optimize_status_handler(
    Path(name): Path<String>,
    Coll(data): Coll,
    headers: HeaderMap,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let now = Utc::now();
    let mut status = optimize_status(&data.db, name.as_str(), now)
        .await
        .map_err(error_to_response)?;
    // A host with an upstream never fits by itself (`optimizes_by_itself`), so the rest of this
    // handler changes nothing there
    let path = optimize_path(&name, "status");
    match upstream::send(&headers, reqwest::Method::GET, &path, None, STATUS_TIMEOUT).await {
        None => {}
        Some(Ok((code, answer))) if code.is_success() => {
            match serde_json::from_value::<OptimizeStatusResponse>(answer) {
                Ok(root) => {
                    status.suggested = status.suggested
                        && root.suggested
                        && root.proposal.is_none()
                        && !root.optimizing;
                    status.auto_optimize = root.auto_optimize;
                    status.optimizing = root.optimizing;
                    status.proposal = root.proposal;
                }
                Err(e) => log::warn!("The upstream's optimize status didn't parse: {e}"),
            }
        }
        Some(Ok((code, _))) => log::debug!("The upstream answered its optimize status with {code}"),
        Some(Err(e)) => log::debug!("{e}"),
    }
    let running = auto_optimizing(&data.id);
    if !running
        && auto_optimize_due(&data.db, name.as_str(), now)
            .await
            .map_err(error_to_response)?
    {
        start_auto_optimize(Arc::clone(&data), name);
        status.optimizing = true;
        status.suggested = false;
    } else if running {
        status.optimizing = true;
        status.suggested = false;
    }
    Ok(Json(status))
}

/// The collections fitting parameters by themselves now, by id, so each fits them once at a time.
#[cfg(not(target_family = "wasm"))]
static AUTO_OPTIMIZING: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

#[cfg(not(target_family = "wasm"))]
fn auto_optimizing(collection: &str) -> bool {
    AUTO_OPTIMIZING.lock().unwrap().contains(collection)
}

/// Fits the parameters of `collection` in the background, for `auto_optimize`.
#[cfg(not(target_family = "wasm"))]
fn start_auto_optimize(collection: Arc<spares_core::collection::Collection>, scheduler: String) {
    if !AUTO_OPTIMIZING
        .lock()
        .unwrap()
        .insert(collection.id.clone())
    {
        return;
    }
    // In the request's collection, which `spawn` carries over
    spares_core::collection::spawn(async move {
        match auto_optimize(&collection.db, &scheduler, Utc::now()).await {
            Ok(Some(p)) => log::info!(
                "Fitted parameters that predict the reviews better ({} to {}), waiting to be applied",
                p.current.log_loss,
                p.optimized.log_loss
            ),
            Ok(None) => log::info!("Fitted parameters that predict the reviews no better"),
            Err(e) => log::warn!("Failed to optimize the scheduler's parameters: {e}"),
        }
        AUTO_OPTIMIZING.lock().unwrap().remove(&collection.id);
    });
}

/// Saves the parameters `auto_optimize` proposed and reschedules every card with them.
///
/// On a host with an upstream, whose proposals are the root's, the root applies them: this host
/// syncs first, so the root reschedules the cards as reviewed here, then asks the root, then syncs
/// again for the parameters and cards. The root's event can only be undone there, so the answer
/// has no `event_id`.
#[cfg(not(target_family = "wasm"))]
pub(crate) async fn apply_optimize_proposal_handler(
    Path(name): Path<String>,
    Coll(data): Coll,
    headers: HeaderMap,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    if upstream::exists() {
        Box::pin(sync_with_upstream(
            &data.db,
            "before applying the root's parameters",
        ))
        .await;
        let path = optimize_path(&name, "proposal");
        let (code, answer) =
            upstream::required(&headers, reqwest::Method::POST, &path, APPLY_TIMEOUT).await?;
        if !code.is_success() {
            return Err((code, Json(answer)));
        }
        let mut res: OptimizeResponse = serde_json::from_value(answer).map_err(|e| {
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "message": format!("The upstream's answer didn't parse: {e}") })),
            )
        })?;
        res.event_id = None;
        Box::pin(sync_with_upstream(
            &data.db,
            "for the parameters the root applied",
        ))
        .await;
        return Ok(Json(res));
    }
    let res = apply_optimize_proposal(&data.db, name.as_str(), Utc::now())
        .await
        .map_err(error_to_response)?;
    Ok(Json(res))
}

/// Discards the parameters `auto_optimize` proposed: on the root, for a host with an upstream.
#[cfg(not(target_family = "wasm"))]
pub(crate) async fn discard_optimize_proposal_handler(
    Path(name): Path<String>,
    Coll(data): Coll,
    headers: HeaderMap,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    if upstream::exists() {
        let path = optimize_path(&name, "proposal");
        let (code, answer) =
            upstream::required(&headers, reqwest::Method::DELETE, &path, STATUS_TIMEOUT).await?;
        if !code.is_success() {
            return Err((code, Json(answer)));
        }
    }
    discard_optimize_proposal(&data.db)
        .await
        .map_err(error_to_response)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct DismissRequest {
    /// When it was dismissed, for a dismissal a browser kept before the host did; now
    /// by default
    #[serde(default)]
    since: Option<FittedAt>,
}

/// Dismisses the suggestion to optimize (see `dismiss_optimize_suggestion`), here and, on a host
/// with an upstream, on the root too, which then holds off fitting by itself as long. An
/// unreachable upstream is logged: the dismissal here still holds for this host.
#[cfg(not(target_family = "wasm"))]
pub(crate) async fn dismiss_optimize_suggestion_handler(
    Path(name): Path<String>,
    Coll(data): Coll,
    headers: HeaderMap,
    Json(body): Json<DismissRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    dismiss_optimize_suggestion(&data.db, name.as_str(), body.since, Utc::now())
        .await
        .map_err(error_to_response)?;
    let path = optimize_path(&name, "dismiss");
    let request = json!({ "since": body.since });
    match upstream::send(
        &headers,
        reqwest::Method::POST,
        &path,
        Some(request),
        STATUS_TIMEOUT,
    )
    .await
    {
        None => {}
        Some(Ok((code, _))) if code.is_success() => {}
        Some(Ok((code, answer))) => {
            log::warn!("The upstream refused the dismissal with {code}: {answer}");
        }
        Some(Err(e)) => log::warn!("{e}"),
    }
    Ok(StatusCode::NO_CONTENT)
}

/// How long a host waits for its upstream's optimize status, discard or dismissal.
#[cfg(not(target_family = "wasm"))]
const STATUS_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
/// How long it waits for the upstream to apply parameters, which reschedules every card.
#[cfg(not(target_family = "wasm"))]
const APPLY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);

/// The upstream's path for `rest` of the optimize routes: those under `/api/sync/`, which the
/// host's `sync` token can reach. Scheduler names are letters, digits and `-`/`_` (see
/// `spares_core::schedulers::scheduler_names`); any other character is dropped, and the upstream
/// refuses the name.
#[cfg(not(target_family = "wasm"))]
fn optimize_path(scheduler: &str, rest: &str) -> String {
    let scheduler: String = scheduler
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect();
    format!("/api/sync/optimize/{scheduler}/{rest}")
}

/// Syncs with the upstream now, as `POST /api/sync/run` does. A failure is logged: automatic sync
/// tries again later.
#[cfg(not(target_family = "wasm"))]
async fn sync_with_upstream(db: &sqlx::SqlitePool, why: &str) {
    let temp_dir = match crate::handlers::sync::temp_dir() {
        Ok(dir) => dir,
        Err((_, Json(e))) => {
            log::warn!("Failed to sync {why}: {e}");
            return;
        }
    };
    let db = db.clone();
    let synced = Box::pin(spares_core::notes_vcs::run_exclusive(async move {
        spares_core::sync::files::sync_now(&db, spares_core::sync::run::SyncMode::Normal, &temp_dir)
            .await
    }))
    .await;
    if let Err(e) = synced {
        log::warn!("Failed to sync {why}: {e}");
    }
}

/// The optimize state of a host with an upstream is the root's: only the root fits by itself, so
/// its proposals, and the dismissals that hold that off, are kept there. These send a request
/// for that on to the upstream, with the host's token, like the sync's relay
/// (`crate::handlers::relay`). A `sync` token can apply the root's parameters this way, which
/// reschedules every card: no more than the sync it is for can change.
#[cfg(not(target_family = "wasm"))]
mod upstream {
    use axum::Json;
    use axum::http::HeaderMap;
    use axum::http::StatusCode;
    use serde_json::Value;
    use serde_json::json;
    use spares_core::sync::protocol::SYNC_PROTOCOL_HEADER;
    use spares_core::sync::protocol::SYNC_PROTOCOL_VERSION;
    use spares_core::sync::protocol::SYNC_VIA_HEADER;

    use crate::handlers::relay;

    pub(super) fn exists() -> bool {
        relay::upstream().is_some()
    }

    /// Sends a request to the upstream and returns its status and JSON answer (`null` for none),
    /// or `None` without an upstream.
    pub(super) async fn send(
        headers: &HeaderMap,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
        timeout: std::time::Duration,
    ) -> Option<Result<(StatusCode, Value), String>> {
        let (url, token) = relay::upstream()?;
        if url.contains(['?', '#']) {
            return Some(Err(format!("Invalid upstream URL {url}")));
        }
        let client = match reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(timeout)
            .build()
        {
            Ok(client) => client,
            Err(e) => return Some(Err(e.to_string())),
        };
        let mut request = client
            .request(method, format!("{url}{path}"))
            .header(SYNC_PROTOCOL_HEADER, SYNC_PROTOCOL_VERSION.to_string())
            .header(SYNC_VIA_HEADER, relay::via(headers));
        if let Some(body) = body {
            request = request.json(&body);
        }
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        Some(
            async {
                let answer = request
                    .send()
                    .await
                    .map_err(|e| format!("This host's upstream {url} can't be reached: {e}"))?;
                let code = StatusCode::from_u16(answer.status().as_u16())
                    .unwrap_or(StatusCode::BAD_GATEWAY);
                let bytes = answer
                    .bytes()
                    .await
                    .map_err(|e| format!("Failed to read {url}'s answer: {e}"))?;
                let value = if bytes.is_empty() {
                    Value::Null
                } else {
                    serde_json::from_slice(&bytes)
                        .map_err(|e| format!("{url}'s answer isn't JSON: {e}"))?
                };
                Ok((code, value))
            }
            .await,
        )
    }

    /// [`send`] without a body, for a request that has to reach the upstream: one it can't is a
    /// 502 saying so.
    pub(super) async fn required(
        headers: &HeaderMap,
        method: reqwest::Method,
        path: &str,
        timeout: std::time::Duration,
    ) -> Result<(StatusCode, Value), (StatusCode, Json<Value>)> {
        match send(headers, method, path, None, timeout).await {
            Some(Ok(answer)) => Ok(answer),
            Some(Err(message)) => Err((
                StatusCode::BAD_GATEWAY,
                Json(json!({ "message": message, "unreachable": true })),
            )),
            None => Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "message": "This host has no upstream" })),
            )),
        }
    }
}

/// The next interval of each rating for example cards, with the collection's settings or those the
/// request tries in their place (`spares_core::api::scheduler::preview_intervals`).
pub(crate) async fn preview_intervals_handler(
    Path(name): Path<String>,
    Coll(_data): Coll,
    Json(body): Json<spares_core::schema::review::IntervalPreviewRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let res = spares_core::api::scheduler::preview_intervals(name.as_str(), body, Utc::now())
        .map_err(error_to_response)?;
    Ok(Json(res))
}

pub(crate) async fn reschedule_scheduler_handler(
    Path(name): Path<String>,
    Coll(data): Coll,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let res = reschedule_scheduler(&data.db, name.as_str(), Utc::now())
        .await
        .map_err(error_to_response)?;
    Ok(Json(res))
}

pub(crate) async fn reschedule_preview_handler(
    Path(name): Path<String>,
    Coll(data): Coll,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let res = reschedule_preview(&data.db, name.as_str())
        .await
        .map_err(error_to_response)?;
    Ok(Json(res))
}
