use axum::Json;
use axum::extract::Path;
use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::Utc;
use spares_core::api::browser_render::get_note_render;
use spares_core::api::note::count_notes;
use spares_core::api::note::create_notes;
use spares_core::api::note::delete_notes;
use spares_core::api::note::export::export_notes;
use spares_core::api::note::find_live_note_by_block_order;
use spares_core::api::note::get_duplicate_keywords;
use spares_core::api::note::get_keywords;
use spares_core::api::note::get_note;
use spares_core::api::note::get_note_graph;
use spares_core::api::note::get_note_links;
use spares_core::api::note::get_unmatched_keywords;
use spares_core::api::note::list_live_notes;
use spares_core::api::note::list_notes;
use spares_core::api::note::relocate_live_cards;
use spares_core::api::note::render_notes;
use spares_core::api::note::search_keyword;
use spares_core::api::note::search_notes;
use spares_core::api::note::search_page;
use spares_core::api::note::update_notes;
use spares_core::api::note::update_notes_batch;
use spares_core::config::read_external_config;
use spares_core::model::NoteId;
use spares_core::notes_vcs::run_shared;
use spares_core::parsers::get_all_parsers;
use spares_core::schema::FilterOptions;
use spares_core::schema::note::CreateNotesRequest;
use spares_core::schema::note::DeleteNotesRequest;
use spares_core::schema::note::ExportNotesRequest;
use spares_core::schema::note::FindLiveNoteRequest;
use spares_core::schema::note::FindLiveNoteResponse;
use spares_core::schema::note::ListLiveNotesRequest;
use spares_core::schema::note::ListLiveNotesResponse;
use spares_core::schema::note::LiveNoteId;
use spares_core::schema::note::NoteGraphRequest;
use spares_core::schema::note::NoteLinksRequest;
use spares_core::schema::note::RelocateLiveCardsRequest;
use spares_core::schema::note::RenderNotesRequest;
use spares_core::schema::note::SearchKeywordRequest;
use spares_core::schema::note::SearchNotesRequest;
use spares_core::schema::note::SearchPageRequest;
use spares_core::schema::note::UpdateNotesRequest;

use crate::Coll;
use crate::handlers::error_to_response;

pub(crate) async fn create_notes_handler(
    Coll(data): Coll,
    Json(body): Json<CreateNotesRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let db = data.db.clone();
    let result =
        run_shared(
            async move { create_notes(&db, body, Utc::now(), &get_all_parsers(), true).await },
        )
        .await
        .map_err(error_to_response)?;
    Ok(Json(result))
}

/// Imports a table of cards (CSV, TSV, or pasted from a spreadsheet) as new notes, or previews it
/// (`spares_core::adapters::impls::delimited`).
pub(crate) async fn import_table_handler(
    Coll(data): Coll,
    Json(body): Json<spares_core::adapters::impls::delimited::ImportTableRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let db = data.db.clone();
    // Boxed, as creating many notes is a large future
    let result = run_shared(Box::pin(async move {
        spares_core::adapters::impls::delimited::import_table(&db, body, Utc::now()).await
    }))
    .await
    .map_err(error_to_response)?;
    Ok(Json(result))
}

pub(crate) async fn get_note_handler(
    Path(id): Path<NoteId>,
    Coll(data): Coll,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let note_res = get_note(&data.db, id).await.map_err(error_to_response)?;
    Ok(Json(note_res))
}

pub(crate) async fn get_note_render_handler(
    Path(id): Path<NoteId>,
    Coll(data): Coll,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let response = get_note_render(&data.db, id, &get_all_parsers())
        .await
        .map_err(error_to_response)?;
    Ok(Json(response))
}

pub(crate) async fn update_notes_handler(
    Coll(data): Coll,
    Json(body): Json<UpdateNotesRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let db = data.db.clone();
    let update_notes_res =
        run_shared(
            async move { update_notes(&db, body, Utc::now(), &get_all_parsers(), true).await },
        )
        .await
        .map_err(error_to_response)?;
    Ok(Json(update_notes_res))
}

/// `PATCH /api/notes/batch`: several updates, such as the notes of an import, in one request, with
/// one commit of the notes repository (see `update_notes_batch`)
pub(crate) async fn update_notes_batch_handler(
    Coll(data): Coll,
    Json(bodies): Json<Vec<UpdateNotesRequest>>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let db = data.db.clone();
    let responses = run_shared(async move {
        update_notes_batch(&db, bodies, Utc::now(), &get_all_parsers(), true).await
    })
    .await
    .map_err(error_to_response)?;
    Ok(Json(responses))
}

pub(crate) async fn delete_notes_handler(
    Coll(data): Coll,
    Json(body): Json<DeleteNotesRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let db = data.db.clone();
    let delete_notes_res =
        run_shared(async move { delete_notes(&db, body, &get_all_parsers(), true).await })
            .await
            .map_err(error_to_response)?;
    Ok(Json(delete_notes_res))
}

pub(crate) async fn list_notes_handler(
    opts: Query<FilterOptions>,
    Coll(data): Coll,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let list_notes_res = list_notes(&data.db, opts.0)
        .await
        .map_err(error_to_response)?;
    Ok(Json(list_notes_res))
}

/// How many notes there are, for the pages `GET /api/notes` has.
pub(crate) async fn count_notes_handler(
    Coll(data): Coll,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let count = count_notes(&data.db).await.map_err(error_to_response)?;
    Ok(Json(count))
}

pub(crate) async fn search_notes_handler(
    Coll(data): Coll,
    Json(body): Json<SearchNotesRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let search_notes_res = search_notes(&data.db, body)
        .await
        .map_err(error_to_response)?;
    Ok(Json(search_notes_res))
}

/// One page of a search's results, with how many there are in all.
pub(crate) async fn search_page_handler(
    Coll(data): Coll,
    Json(body): Json<SearchPageRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let page = search_page(&data.db, body)
        .await
        .map_err(error_to_response)?;
    Ok(Json(page))
}

/// The fields a search query can use, with the kind of value each holds and an example, as
/// `spares note search --fields` lists them.
pub(crate) async fn search_fields_handler() -> impl IntoResponse {
    Json(spares_core::search::fields())
}

#[derive(Debug, serde::Deserialize)]
pub(crate) struct ExplainRequest {
    query: String,
    /// What the query is run for, which changes the SQL
    item: spares_core::search::QueryReturnItemType,
}

/// `POST /api/search/explain`: how `query` was parsed and the SQL it runs, as `spares note search
/// --explain` prints them. Uses the active collection's settings (timezone, day start, leech
/// threshold, scheduler weights).
pub(crate) async fn search_explain_handler(
    Coll(_data): Coll,
    Json(body): Json<ExplainRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let explanation =
        spares_core::search::explain(&body.query, body.item).map_err(error_to_response)?;
    Ok(Json(serde_json::json!({ "explanation": explanation })))
}

pub(crate) async fn search_examples_handler() -> impl IntoResponse {
    Json(spares_core::search::examples())
}

pub(crate) async fn search_keyword_handler(
    Coll(data): Coll,
    Json(body): Json<SearchKeywordRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let search_keyword_res = search_keyword(&data.db, body)
        .await
        .map_err(error_to_response)?;
    Ok(Json(search_keyword_res))
}

#[cfg(not(target_family = "wasm"))]
pub(crate) async fn generate_note_files_handler(
    Coll(data): Coll,
    auth: Option<axum::Extension<crate::handlers::auth::Auth>>,
    host: Option<axum::Extension<std::sync::Arc<crate::host::Host>>>,
    Json(body): Json<RenderNotesRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    if body.overridden_output_raw_dir.is_some() {
        let allowed = match (auth, host) {
            (Some(auth), Some(host)) => {
                auth.user.admin
                    && auth.device.is_some()
                    && host.config.signups == crate::host::Signups::Closed
            }
            _ => false,
        };
        if !allowed {
            return Err((
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({
                    "message": "overridden_output_raw_dir is only allowed for an admin device token on a closed host"
                })),
            ));
        }
    }
    let db = data.db.clone();
    run_shared(async move { render_notes(&db, body, &get_all_parsers()).await })
        .await
        .map_err(error_to_response)?;
    Ok(StatusCode::OK)
}

pub(crate) async fn find_live_note_handler(
    Coll(data): Coll,
    Json(body): Json<FindLiveNoteRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let id = find_live_note_by_block_order(&data.db, &body.live_sync_name, body.block_order)
        .await
        .map_err(error_to_response)?;
    Ok(Json(FindLiveNoteResponse { id }))
}

pub(crate) async fn list_live_notes_handler(
    Coll(data): Coll,
    Json(body): Json<ListLiveNotesRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let notes = list_live_notes(&data.db, &body.live_sync_name)
        .await
        .map_err(error_to_response)?
        .into_iter()
        .map(|(block_order, id)| LiveNoteId { block_order, id })
        .collect();
    Ok(Json(ListLiveNotesResponse { notes }))
}

pub(crate) async fn relocate_live_cards_handler(
    Coll(data): Coll,
    Json(body): Json<RelocateLiveCardsRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let db = data.db.clone();
    let response =
        run_shared(async move { relocate_live_cards(&db, body, Utc::now(), true).await })
            .await
            .map_err(error_to_response)?;
    Ok(Json(response))
}

pub(crate) async fn get_unmatched_keywords_handler(
    Coll(data): Coll,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let unmatched_keywords = get_unmatched_keywords(&data.db)
        .await
        .map_err(error_to_response)?;
    Ok(Json(unmatched_keywords))
}

pub(crate) async fn get_note_links_handler(
    Coll(data): Coll,
    Json(body): Json<NoteLinksRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let note_links = get_note_links(&data.db, body)
        .await
        .map_err(error_to_response)?;
    Ok(Json(note_links))
}

/// The notes a query finds and the notes they link to, for the graph page.
pub(crate) async fn get_note_graph_handler(
    Coll(data): Coll,
    Json(body): Json<NoteGraphRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let graph = get_note_graph(&data.db, body)
        .await
        .map_err(error_to_response)?;
    Ok(Json(graph))
}

pub(crate) async fn export_notes_handler(
    Coll(data): Coll,
    Json(body): Json<ExportNotesRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let config = read_external_config().map_err(error_to_response)?;
    let result = export_notes(&data.db, body, &config, &get_all_parsers())
        .await
        .map_err(error_to_response)?;
    Ok(Json(result))
}

/// The cards of a query's notes as a CSV or an Anki package
/// (`spares_core::api::note::export_cards`).
pub(crate) async fn export_cards_handler(
    Coll(data): Coll,
    Json(body): Json<spares_core::api::note::export_cards::ExportCardsRequest>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let result = spares_core::api::note::export_cards::export_cards(&data.db, body, Utc::now())
        .await
        .map_err(error_to_response)?;
    Ok(Json(result))
}

pub(crate) async fn get_duplicate_keywords_handler(
    Coll(data): Coll,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let duplicate_keywords = get_duplicate_keywords(&data.db)
        .await
        .map_err(error_to_response)?;
    Ok(Json(duplicate_keywords))
}

pub(crate) async fn get_keywords_handler(
    Coll(data): Coll,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let keywords = get_keywords(&data.db).await.map_err(error_to_response)?;
    Ok(Json(keywords))
}
