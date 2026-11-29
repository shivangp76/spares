//! spares in a browser: a copy of the collection that works offline and syncs with the server like
//! the laptop does (see `spares_core::sync`, "More replicas").
//!
//! The web app runs it in a Dedicated Worker, where the browser's storage is reachable
//! synchronously, and sends it requests over `postMessage`:
//!
//! - [`open`] opens the copy in the browser's storage ([`storage`]).
//! - [`handle`] answers an API request with the server's own router, as far as it can without the
//!   server ([`spares_server::route::create_local_router`]). Requests it can't answer get
//!   `503 {"needs_server": true}`, which the web app sends to the server instead.
//! - [`enroll`], [`sync`] and [`unenroll`] talk to the server, through the browser's `fetch`.
//!   [`load_snapshot`] fills a copy without one, for the web app's demo.
//! - [`pending_notes`] and [`render_assets`] tell the web app what to show for notes the server
//!   hasn't rendered yet, and what to download for Typst cards. [`web_renders`] tells the device
//!   which HTML files for web clients the web app has downloaded. [`media_file`] gives it an image
//!   or clip added here, to show until the server has it. [`pandoc_config`] gives it what it
//!   converts the Markdown cards of notes changed here with.
//!
//! **What runs where.** The device runs `spares_core` on its own database: reviews and their
//! scheduling, searches, statistics, creating and editing notes, tags and undo. It adds images,
//! audio and image occlusions, and keeps the server's image occlusions, which notes are parsed with
//! ([`media`]). It writes no note or card files and renders nothing (see
//! [`spares_core::platform`]): the server does that once a sync brings it the device's changes.
//! It matches the links between notes itself, since links aren't synced ([`match_links`]).
//! Only the images of image occlusions in Typst cards, which the web app compiles, and in Markdown
//! cards, which it shows from their source until the server renders them, are made here
//! ([`media_file`]), so they show offline and as soon as a note changes.
//! Settings come from the server's `config.toml` at each sync, and are read-only here.
//!
//! Errors are JS `Error`s with a `message`, and `full_sync_required` (then the user has to choose
//! between downloading the server's copy and uploading this one), `not_enrolled` (the device has
//! to set up its copy again), `unreachable` (the server couldn't be reached) or `busy` (the server
//! is busy with another change, such as a full upload's files, so the sync can be tried again
//! shortly) when those apply.
#![cfg(target_family = "wasm")]

mod media;
mod remote;
mod storage;

use std::path::Path;

use axum::body::Body;
use spares_core::Error;
use spares_core::config::get_replica;
use spares_core::parsers::read_device_card;
use spares_core::sync::http::HttpRemote;
use spares_core::sync::http::RemoteAuth;
use spares_core::sync::run::SyncMode;
use tower::ServiceExt;
use wasm_bindgen::prelude::*;

use crate::remote::DeviceRemote;
use crate::storage::opened;

/// The largest response body [`handle`] collects: a whole note export fits.
const MAX_RESPONSE: usize = 512 * 1024 * 1024;

fn js_error(message: &str) -> JsValue {
    js_sys::Error::new(message).into()
}

/// `e` as a JS `Error`, with `full_sync_required`, `not_enrolled`, `unreachable` or `busy` set
/// when they apply.
fn core_error(e: &Error) -> JsValue {
    let error = js_sys::Error::new(&e.to_string());
    let flag = match e {
        Error::FullSyncRequired(_) => Some("full_sync_required"),
        Error::NotEnrolled(_) => Some("not_enrolled"),
        Error::SyncUnreachable(_) => Some("unreachable"),
        Error::NotesVcsBusy => Some("busy"),
        _ => None,
    };
    if let Some(flag) = flag {
        let _ = js_sys::Reflect::set(&error, &flag.into(), &JsValue::TRUE);
    }
    error.into()
}

/// Held while the links between notes are matched, so that a request waits for them instead of
/// reading half-matched ones.
static MATCHING_LINKS: futures::lock::Mutex<()> = futures::lock::Mutex::new(());

/// Matches the links between notes if a change since they were last matched may have changed
/// them ([`spares_core::api::note::match_note_links`]). [`handle`] starts it once it has answered
/// a request, so saving a note doesn't wait for it, and waits for it before answering the next
/// one, which may read links: a page, the review queue (`new_after_linked_notes`) or a search with
/// `link:`. A request that changes no notes leaves nothing to match, so it only reads a flag.
async fn match_links(db: &sqlx::SqlitePool) -> Result<(), JsValue> {
    let _matching = MATCHING_LINKS.lock().await;
    spares_core::api::note::match_note_links(db)
        .await
        .map_err(|e| core_error(&e))
}

#[wasm_bindgen]
extern "C" {
    /// `console.error`, for work that has no caller to return an error to.
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn console_error(error: &JsValue);
}

/// A serializable value as a JS one, through JSON
fn to_js(value: &impl serde::Serialize) -> Result<JsValue, JsValue> {
    let json = serde_json::to_string(value).map_err(|e| js_error(&e.to_string()))?;
    js_sys::JSON::parse(&json)
}

fn remote(server: &str, key: Option<String>) -> Result<DeviceRemote, JsValue> {
    Ok(DeviceRemote(
        HttpRemote::new(
            server,
            key.map_or(RemoteAuth::None, |csrf_token| RemoteAuth::Session {
                csrf_token,
            }),
        )
        .map_err(|e| core_error(&e))?,
    ))
}

/// Opens the copy, creating an empty one the first time, and returns [`status`].
#[wasm_bindgen]
pub async fn open(directory: String) -> Result<JsValue, JsValue> {
    console_error_panic_hook::set_once();
    storage::open(&directory).await?;
    status().await
}

/// `{replica, dirty, usn, epoch, last_sync_at, needs_full_sync, conflicts}`: the device's replica
/// number (`null` before it enrolls), how many rows changed since the last sync, and the rest of
/// `spares_core::sync::run::LocalSyncState`.
#[wasm_bindgen]
pub async fn status() -> Result<JsValue, JsValue> {
    let opened = opened()?;
    let mut state = serde_json::to_value(
        spares_core::sync::run::local_state(&opened.db)
            .await
            .map_err(|e| core_error(&e))?,
    )
    .map_err(|e| js_error(&e.to_string()))?;
    let dirty = spares_core::sync::dirty_count(&opened.db)
        .await
        .map_err(|e| core_error(&e))?;
    state["dirty"] = dirty.into();
    state["replica"] = get_replica().ok().map(|r| r.number()).into();
    to_js(&state)
}

/// Answers an API request: `{status, headers, body}`, where `headers` are `[name, value]` pairs
/// and `body` a `Uint8Array`. `headers` are pairs too.
#[wasm_bindgen]
pub async fn handle(
    method: String,
    uri: String,
    headers: js_sys::Array,
    body: Option<Vec<u8>>,
) -> Result<JsValue, JsValue> {
    let opened = opened()?;
    match_links(&opened.db).await?;
    let router = opened.router.clone();
    let mut request = axum::http::Request::builder()
        .method(method.as_str())
        .uri(&uri);
    for pair in headers.iter() {
        let pair = js_sys::Array::from(&pair);
        if let (Some(name), Some(value)) = (pair.get(0).as_string(), pair.get(1).as_string()) {
            request = request.header(name, value);
        }
    }
    let request = request
        .body(Body::from(body.unwrap_or_default()))
        .map_err(|e| js_error(&format!("{method} {uri}: {e}")))?;
    let response = match router.oneshot(request).await {
        Ok(response) => response,
        Err(never) => match never {},
    };
    let (parts, body) = response.into_parts();
    let body = axum::body::to_bytes(body, MAX_RESPONSE)
        .await
        .map_err(|e| js_error(&format!("{method} {uri}: {e}")))?;
    media::save_written(&opened.device).await?;
    // A note it changed may have changed the links: match them once the response is on its way
    let db = opened.db.clone();
    wasm_bindgen_futures::spawn_local(async move {
        if let Err(e) = match_links(&db).await {
            console_error(&e);
        }
    });
    let headers = js_sys::Array::new();
    for (name, value) in &parts.headers {
        if let Ok(value) = value.to_str() {
            headers.push(&js_sys::Array::of2(&name.as_str().into(), &value.into()));
        }
    }
    let result = js_sys::Object::new();
    js_sys::Reflect::set(&result, &"status".into(), &parts.status.as_u16().into())?;
    js_sys::Reflect::set(&result, &"headers".into(), &headers)?;
    js_sys::Reflect::set(
        &result,
        &"body".into(),
        &js_sys::Uint8Array::from(body.as_ref()),
    )?;
    Ok(result.into())
}

/// Asks `server` for a replica number for this device, named `name` in its list of devices, and
/// keeps it. Then [`sync`] with `"full_download"` fills the copy.
#[wasm_bindgen]
pub async fn enroll(server: String, key: Option<String>, name: String) -> Result<u8, JsValue> {
    let opened = opened()?;
    if let Some(replica) = storage::load_replica(&opened.device).await? {
        return Err(js_error(&format!(
            "this device is already replica {}",
            replica.number()
        )));
    }
    let response = remote(&server, key)?
        .0
        .enroll(&name)
        .await
        .map_err(|e| core_error(&e))?;
    let replica = response
        .replica
        .to_string()
        .parse()
        .map_err(|e: String| js_error(&e))?;
    storage::save_replica(&opened.device, Some(replica)).await?;
    Ok(response.replica)
}

/// Syncs with `server` and returns `spares_core::sync::run::SyncReport`. `mode` is `"normal"`,
/// `"full_download"` (replace this copy with the server's) or `"full_upload"` (replace the
/// server's, which makes every other device download it). First it uploads the images, audio and
/// image occlusions added here. Then it updates the config and parser templates from the server,
/// and downloads its new image occlusions ([`media`]).
#[wasm_bindgen]
pub async fn sync(server: String, key: Option<String>, mode: String) -> Result<JsValue, JsValue> {
    let opened = opened()?;
    let mode: SyncMode = serde_json::from_value(serde_json::Value::String(mode.clone()))
        .map_err(|_| js_error(&format!("unknown sync mode `{mode}`")))?;
    let remote = remote(&server, key)?;
    // A full download drops what they were added to
    if mode != SyncMode::FullDownload {
        media::upload(&opened.db, &opened.device, &remote.0).await?;
    }
    let report = spares_core::sync::run::sync(&opened.db, &remote, mode, Path::new(""))
        .await
        .map_err(|e| core_error(&e));
    // A download's snapshot, which `restore` attached
    for file in storage::TEMP_FILES {
        storage::remove_file(&opened.vfs, file)?;
    }
    let report = report?;
    let config = remote.0.device_config().await.map_err(|e| core_error(&e))?;
    storage::save_config(&opened.device, &config).await?;
    media::download(&opened.device, &remote.0).await?;
    // Links aren't synced, so the device matches them for the notes the sync brought, in the
    // background like the sync, before the next page reads them
    match_links(&opened.db).await?;
    to_js(&report)
}

/// Fills an empty copy with `snapshot`, a collection's database, instead of a server's, and
/// returns `spares_core::sync::run::SyncReport` as [`sync`] does. `config` is the server's
/// `spares_core::sync::devices::DeviceConfig` as JSON (`GET /api/sync/config`), and
/// `image_occlusion_names` and `image_occlusion_files` its image occlusion files, which a sync
/// would download. The copy is `replica` from then on, and has no server: [`sync`] and
/// [`unenroll`] fail. For the web app's demo, which loads a collection from static files.
#[wasm_bindgen]
pub async fn load_snapshot(
    snapshot: Vec<u8>,
    config: String,
    replica: u8,
    image_occlusion_names: Vec<String>,
    image_occlusion_files: Vec<js_sys::Uint8Array>,
) -> Result<JsValue, JsValue> {
    let opened = opened()?;
    if let Some(replica) = storage::load_replica(&opened.device).await? {
        return Err(js_error(&format!(
            "this device is already replica {}",
            replica.number()
        )));
    }
    if image_occlusion_names.len() != image_occlusion_files.len() {
        return Err(js_error("each image occlusion file needs a name"));
    }
    let config: spares_core::sync::devices::DeviceConfig =
        serde_json::from_str(&config).map_err(|e| js_error(&format!("the config: {e}")))?;
    let replica = replica
        .to_string()
        .parse()
        .map_err(|e: String| js_error(&e))?;
    let report = spares_core::sync::run::load_snapshot(
        &opened.db,
        &remote::SnapshotRemote(snapshot),
        Path::new(""),
    )
    .await
    .map_err(|e| core_error(&e));
    for file in storage::TEMP_FILES {
        storage::remove_file(&opened.vfs, file)?;
    }
    let report = report?;
    storage::save_replica(&opened.device, Some(replica)).await?;
    storage::save_config(&opened.device, &config).await?;
    let files = image_occlusion_names
        .into_iter()
        .zip(image_occlusion_files.iter().map(js_sys::Uint8Array::to_vec))
        .collect();
    media::keep_image_occlusions(&opened.device, files).await?;
    match_links(&opened.db).await?;
    to_js(&report)
}

/// Frees this device's replica number on `server`, and deletes the copy. Sync first: changes that
/// haven't reached the server are lost.
#[wasm_bindgen]
pub async fn unenroll(server: String, key: Option<String>) -> Result<(), JsValue> {
    let opened = opened()?;
    if let Some(replica) = storage::load_replica(&opened.device).await? {
        remote(&server, key)?
            .0
            .unenroll(replica.number())
            .await
            .map_err(|e| core_error(&e))?;
    }
    storage::forget(&opened).await
}

/// Deletes the copy without telling the server, for a device the server no longer has enrolled
/// (`not_enrolled`): its number may belong to another device by now.
#[wasm_bindgen]
pub async fn forget() -> Result<(), JsValue> {
    storage::forget(&opened()?).await
}

/// Deletes the copy in `directory` without opening it, for a copy that can't be opened (one whose
/// collection the migrations refuse, say). Its changes not synced yet are lost, and the server is
/// not told: the page frees the device's number there itself.
#[wasm_bindgen]
pub async fn discard(directory: String) -> Result<(), JsValue> {
    console_error_panic_hook::set_once();
    storage::discard(&directory).await
}

/// The ids of the notes changed here since the last sync, which the server hasn't rendered yet.
#[wasm_bindgen]
pub async fn pending_notes() -> Result<Vec<i64>, JsValue> {
    sqlx::query_scalar("SELECT id FROM note WHERE usn < 0")
        .fetch_all(&opened()?.db)
        .await
        .map_err(|e| js_error(&e.to_string()))
}

/// `[{path, hash}]`: every file the server read while rendering notes (`render_asset`), such as
/// Typst preambles and images, which Typst cards need to compile offline. A device downloads them
/// with `GET /api/render-assets?path=`, again when the hash changes. Not the images of cards' image
/// occlusions, which the device makes itself ([`media_file`]).
#[wasm_bindgen]
pub async fn render_assets() -> Result<JsValue, JsValue> {
    let assets: Vec<(String, String)> = sqlx::query_as("SELECT path, hash FROM render_asset")
        .fetch_all(&opened()?.db)
        .await
        .map_err(|e| js_error(&e.to_string()))?;
    let assets: Vec<serde_json::Value> = assets
        .into_iter()
        .map(|(path, hash)| serde_json::json!({ "path": path, "hash": hash }))
        .collect();
    to_js(&assets)
}

/// The image, clip or image occlusion file at `path`, as notes name it, if the device has it: the
/// web app shows one added here from it until the server has it. Also the image of a card's image
/// occlusion, which the device makes for the sources of Markdown cards
/// (`spares_core::parsers::read_device_card`).
#[wasm_bindgen]
pub async fn media_file(path: String) -> Result<Option<Vec<u8>>, JsValue> {
    let opened = opened()?;
    let resolved = spares_core::parsers::media_paths::resolve_portable_media_path(&path)
        .and_then(|p| p.to_str().map(str::to_owned))
        .unwrap_or(path);
    if let Some(card) = read_device_card(Path::new(&resolved)).await {
        return card.map(Some).map_err(|e| core_error(&e));
    }
    media::read(&opened.device, &resolved).await
}

/// `{version, web_defaults}`: the server's pandoc version and the contents of its web defaults file
/// (`markdown/web-defaults.yaml`), either `null`. The web app converts the Markdown cards of notes
/// changed here with pandoc's WebAssembly build, as the server renders them, until it does.
#[wasm_bindgen]
pub async fn pandoc_config() -> Result<JsValue, JsValue> {
    let (version, web_defaults) = storage::pandoc_config(&opened()?.device).await?;
    to_js(&serde_json::json!({ "version": version, "web_defaults": web_defaults }))
}

/// Records `paths`, relative to the files directory, as the HTML files for web clients
/// the web app has downloaded (`GET /api/sync/files` lists them next to each rendered file). Notes
/// and cards are shown with them (`web_path`) only then, since the device can't look at the files.
#[wasm_bindgen]
pub async fn web_renders(paths: Vec<String>) -> Result<(), JsValue> {
    storage::save_web_renders(&opened()?.device, &paths.into_iter().collect()).await
}
