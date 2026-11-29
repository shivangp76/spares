//! Stable, programmer-friendly JSON output types for `spares` CLI commands.
//!
//! Conventions shared across every `--output-format json` command:
//! - Note IDs are formatted as letters (e.g. `"gir"`), matching CLI arguments and note filenames.
//! - Timestamps are RFC 3339 UTC strings.
//! - Every list item is a JSON object with named fields (never positional tuple arrays).
//! - File paths are local filesystem paths when talking to the local host; on a remote `--host`,
//!   `raw_path` / `*_raw_path` is `null` and `rendered_path` / `*_rendered_path` is the host URL.

use std::path::Path;

use chrono::DateTime;
use chrono::Utc;
use serde::Serialize;
use serde_json::Value;
use spares_core::model::CardId;
use spares_core::model::LinkRelation;
use spares_core::model::NoteId;
use spares_core::model::NoteLink;
use spares_core::model::Score;
use spares_core::model::SpecialState;
use spares_core::model::StateId;
use spares_core::model::TagId;
use spares_core::parsers::RenderOutputDirectoryType;
use spares_core::parsers::generate_files::CardSide;
use spares_core::parsers::generate_files::RenderOutputType;
use spares_core::parsers::get_output_raw_dir;
use spares_core::schema::card::CardResponse;
use spares_core::schema::note::CardMatch;
use spares_core::schema::note::CardStats;
use spares_core::schema::note::MatchedKeywordResponse;
use spares_core::schema::note::NoteResponse;
use spares_core::schema::note::UnmatchedKeywordResponse;
use spares_core::schema::review::HeldBackCard;
use spares_core::schema::review::NotShownCard;
use spares_core::schema::review::NotShownReason;
use spares_core::schema::review::QueueCard;
use spares_core::schema::review::QueuePosition;
use spares_core::schema::review::QueuePositionResponse;
use spares_core::schema::tag::TagResponse;

use crate::local;
use crate::utils::compute_note_raw_path;
use crate::utils::compute_note_rendered_path;

pub(crate) fn print_json<T: Serialize>(value: &T) {
    println!("{}", serde_json::to_string_pretty(value).unwrap());
}

pub(crate) fn state_name(state: StateId) -> Option<&'static str> {
    match state {
        0 => Some("new"),
        1 => Some("learning"),
        2 => Some("review"),
        3 => Some("relearning"),
        _ => None,
    }
}

fn format_rendered(base_url: &str, local_host: bool, path: &Path) -> String {
    if local_host {
        path.display().to_string()
    } else {
        local::host_file_url(base_url, path)
    }
}

fn note_paths(
    base_url: &str,
    parser_name: &str,
    note_id: NoteId,
) -> (Option<String>, Option<String>) {
    let is_local = local::is_local_host(base_url);
    let raw = if is_local {
        compute_note_raw_path(parser_name, note_id)
            .ok()
            .map(|p| p.display().to_string())
    } else {
        None
    };
    let rendered = compute_note_rendered_path(parser_name, note_id)
        .ok()
        .map(|p| format_rendered(base_url, is_local, &p));
    (raw, rendered)
}

fn card_paths(
    base_url: &str,
    parser_name: &str,
    note_id: NoteId,
    order: u32,
) -> (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
) {
    let is_local = local::is_local_host(base_url);
    let (note_raw, _) = note_paths(base_url, parser_name, note_id);
    let Ok(parser) = crate::utils::find_cli_parser(parser_name) else {
        return (note_raw, None, None, None);
    };
    let order = order as usize;
    let front_raw = if is_local {
        let mut p = get_output_raw_dir(
            parser.get_parser_name(),
            RenderOutputType::Card(order, CardSide::Front),
            None,
        );
        p.push(parser.get_output_filename(RenderOutputType::Card(order, CardSide::Front), note_id));
        p.set_extension(parser.file_extension());
        Some(p.display().to_string())
    } else {
        None
    };
    let mut front_ren = parser.get_output_rendered_dir(RenderOutputDirectoryType::Card);
    front_ren
        .push(parser.get_output_filename(RenderOutputType::Card(order, CardSide::Front), note_id));
    let mut back_ren = parser.get_output_rendered_dir(RenderOutputDirectoryType::Card);
    back_ren
        .push(parser.get_output_filename(RenderOutputType::Card(order, CardSide::Back), note_id));
    (
        note_raw,
        front_raw,
        Some(format_rendered(base_url, is_local, &front_ren)),
        Some(format_rendered(base_url, is_local, &back_ren)),
    )
}

#[derive(Debug, Serialize)]
pub(crate) struct NoteJson {
    pub id: String,
    pub parser_id: i64,
    pub parser_name: String,
    pub raw_path: Option<String>,
    pub rendered_path: Option<String>,
    pub data: String,
    pub tags: Vec<String>,
    pub keywords: Vec<String>,
    pub card_count: usize,
    pub custom_data: Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl NoteJson {
    pub(crate) fn from_response(note: NoteResponse, base_url: &str) -> Self {
        let (raw_path, rendered_path) = note_paths(base_url, &note.parser_name, note.id);
        Self {
            id: note.id.letters(),
            parser_id: note.parser_id,
            parser_name: note.parser_name,
            raw_path,
            rendered_path,
            data: note.data,
            tags: note.tags,
            keywords: note.keywords,
            card_count: note.card_count,
            custom_data: Value::Object(note.custom_data),
            created_at: note.created_at,
            updated_at: note.updated_at,
        }
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct CardJson {
    pub id: CardId,
    pub note_id: String,
    pub order: u32,
    pub parser_name: Option<String>,
    pub note_raw_path: Option<String>,
    pub front_raw_path: Option<String>,
    pub front_rendered_path: Option<String>,
    pub back_rendered_path: Option<String>,
    pub note_tags: Vec<String>,
    pub card_tags: Vec<String>,
    pub keywords: Vec<String>,
    pub state: StateId,
    pub state_name: Option<&'static str>,
    pub special_state: Option<SpecialState>,
    pub flag: spares_core::model::CardFlag,
    pub due: DateTime<Utc>,
    pub stability: f64,
    pub difficulty: f64,
    pub desired_retention: f64,
    pub stats: Option<CardStats>,
    pub custom_data: Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl CardJson {
    pub(crate) fn from_match(m: CardMatch, base_url: &str) -> Self {
        let (note_raw_path, front_raw_path, front_rendered_path, back_rendered_path) =
            card_paths(base_url, &m.parser_name, m.card.note_id, m.card.order);
        Self {
            id: m.card.id,
            note_id: m.card.note_id.letters(),
            order: m.card.order,
            parser_name: Some(m.parser_name),
            note_raw_path,
            front_raw_path,
            front_rendered_path,
            back_rendered_path,
            note_tags: m.note_tags,
            card_tags: m.card_tags,
            keywords: m.keywords,
            state: m.card.state,
            state_name: state_name(m.card.state),
            special_state: m.card.special_state,
            flag: m.card.flag,
            due: m.card.due,
            stability: m.card.stability,
            difficulty: m.card.difficulty,
            desired_retention: m.card.desired_retention,
            stats: Some(m.stats),
            custom_data: m.card.custom_data,
            created_at: m.card.created_at,
            updated_at: m.card.updated_at,
        }
    }

    pub(crate) fn from_response(
        card: CardResponse,
        note: Option<&NoteResponse>,
        base_url: &str,
    ) -> Self {
        let (parser_name, note_tags, keywords, paths) = match note {
            Some(n) => (
                Some(n.parser_name.clone()),
                n.tags.clone(),
                n.keywords.clone(),
                card_paths(base_url, &n.parser_name, card.note_id, card.order),
            ),
            None => (None, Vec::new(), Vec::new(), (None, None, None, None)),
        };
        Self {
            id: card.id,
            note_id: card.note_id.letters(),
            order: card.order,
            parser_name,
            note_raw_path: paths.0,
            front_raw_path: paths.1,
            front_rendered_path: paths.2,
            back_rendered_path: paths.3,
            note_tags,
            card_tags: Vec::new(),
            keywords,
            state: card.state,
            state_name: state_name(card.state),
            special_state: card.special_state,
            flag: card.flag,
            due: card.due,
            stability: card.stability,
            difficulty: card.difficulty,
            desired_retention: card.desired_retention,
            stats: None,
            custom_data: card.custom_data,
            created_at: card.created_at,
            updated_at: card.updated_at,
        }
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct NotesCreatedJson {
    pub notes: Vec<NoteJson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_id: Option<i64>,
}

#[derive(Debug, Serialize)]
pub(crate) struct RescheduleJson {
    pub previous_due: DateTime<Utc>,
    pub due: DateTime<Utc>,
    pub origin: spares_core::model::RescheduleOrigin,
}

#[derive(Debug, Serialize)]
pub(crate) struct CardReviewEntryJson {
    pub id: i64,
    pub kind: spares_core::model::ReviewLogKind,
    pub reviewed_at: DateTime<Utc>,
    pub rating: Option<spares_core::model::RatingId>,
    pub scheduler_name: String,
    pub previous_state: StateId,
    pub scheduled_time: Option<i64>,
    pub recall_duration: Option<i64>,
    pub rate_duration: Option<i64>,
    pub tag_id: Option<spares_core::model::TagId>,
    pub stability: Option<f64>,
    pub difficulty: Option<f64>,
    pub lapse: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reschedule: Option<RescheduleJson>,
}

impl From<spares_core::schema::card::CardReviewEntry> for CardReviewEntryJson {
    fn from(entry: spares_core::schema::card::CardReviewEntry) -> Self {
        Self {
            id: entry.id,
            kind: entry.kind,
            reviewed_at: entry.reviewed_at,
            rating: entry.rating,
            scheduler_name: entry.scheduler_name,
            previous_state: entry.previous_state,
            scheduled_time: entry.scheduled_time,
            recall_duration: entry.recall_duration,
            rate_duration: entry.rate_duration,
            tag_id: entry.tag_id,
            stability: entry.stability,
            difficulty: entry.difficulty,
            lapse: entry.lapse,
            reschedule: entry.reschedule.map(|r| RescheduleJson {
                previous_due: r.previous_due,
                due: r.due,
                origin: r.origin,
            }),
        }
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct QueueCardJson {
    pub card_id: CardId,
    pub note_id: String,
    pub card_order: u32,
    pub state: StateId,
    pub state_name: Option<&'static str>,
    pub due: DateTime<Utc>,
    pub note_preview: String,
}

impl From<QueueCard> for QueueCardJson {
    fn from(c: QueueCard) -> Self {
        Self {
            card_id: c.card_id,
            note_id: c.note_id.letters(),
            card_order: c.card_order,
            state: c.card_state,
            state_name: state_name(c.card_state),
            due: c.due,
            note_preview: c.note_preview,
        }
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct QueuePositionEntryJson {
    pub position: u32,
    #[serde(flatten)]
    pub card: QueueCardJson,
}

impl From<QueuePosition> for QueuePositionEntryJson {
    fn from(p: QueuePosition) -> Self {
        Self {
            position: p.position,
            card: p.card.into(),
        }
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct HeldBackCardJson {
    pub shown_from: DateTime<Utc>,
    #[serde(flatten)]
    pub card: QueueCardJson,
}

impl From<HeldBackCard> for HeldBackCardJson {
    fn from(h: HeldBackCard) -> Self {
        Self {
            shown_from: h.shown_from,
            card: h.card.into(),
        }
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct NotShownCardJson {
    pub reason: NotShownReason,
    #[serde(flatten)]
    pub card: QueueCardJson,
}

impl From<NotShownCard> for NotShownCardJson {
    fn from(n: NotShownCard) -> Self {
        Self {
            reason: n.reason,
            card: n.card.into(),
        }
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct QueuePositionJson {
    pub total: u32,
    pub matching: u32,
    pub positions: Vec<QueuePositionEntryJson>,
    pub held_back: Vec<HeldBackCardJson>,
    pub not_shown_total: u32,
    pub not_shown: Vec<NotShownCardJson>,
    pub not_in_review: u32,
}

impl From<QueuePositionResponse> for QueuePositionJson {
    fn from(r: QueuePositionResponse) -> Self {
        Self {
            total: r.total,
            matching: r.matching,
            positions: r.positions.into_iter().map(Into::into).collect(),
            held_back: r.held_back.into_iter().map(Into::into).collect(),
            not_shown_total: r.not_shown_total,
            not_shown: r.not_shown.into_iter().map(Into::into).collect(),
            not_in_review: r.not_in_review,
        }
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct KeywordEntryJson {
    pub note_id: String,
    pub keyword: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct MatchedKeywordJson {
    pub note_id: String,
    pub matched_keyword: String,
    pub score: Score,
}

impl From<MatchedKeywordResponse> for MatchedKeywordJson {
    fn from(r: MatchedKeywordResponse) -> Self {
        Self {
            note_id: r.note_id.letters(),
            matched_keyword: r.matched_keyword,
            score: r.score,
        }
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct UnmatchedKeywordJson {
    pub note_id: String,
    pub searched_keyword: String,
}

impl From<UnmatchedKeywordResponse> for UnmatchedKeywordJson {
    fn from(r: UnmatchedKeywordResponse) -> Self {
        Self {
            note_id: r.note_id.letters(),
            searched_keyword: r.searched_keyword,
        }
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct DuplicateKeywordJson {
    pub keyword: String,
    pub note_ids: Vec<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct LinkJson {
    pub parent_note_id: String,
    pub linked_note_id: Option<String>,
    pub order: u32,
    pub searched_keyword: String,
    pub matched_keyword: Option<String>,
    pub score: Option<Score>,
    pub relation: LinkRelation,
}

impl From<NoteLink> for LinkJson {
    fn from(l: NoteLink) -> Self {
        Self {
            parent_note_id: l.parent_note_id.letters(),
            linked_note_id: l.linked_note_id.map(NoteId::letters),
            order: l.order,
            searched_keyword: l.searched_keyword,
            matched_keyword: l.matched_keyword,
            score: l.score,
            relation: l.relation,
        }
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct TagJson {
    pub id: TagId,
    pub name: String,
    pub description: String,
    pub query: Option<String>,
    pub auto_delete: bool,
    pub reschedule: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<TagResponse> for TagJson {
    fn from(t: TagResponse) -> Self {
        Self {
            id: t.id,
            name: t.name,
            description: t.description,
            query: t.query,
            auto_delete: t.auto_delete,
            reschedule: t.reschedule,
            created_at: t.created_at,
            updated_at: t.updated_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use serde_json::json;

    use super::*;

    #[test]
    fn keyword_link_and_tag_json_shapes_use_letter_ids_and_rfc3339() {
        let note_id: NoteId = "gir".parse().unwrap();
        let linked_id: NoteId = "abc".parse().unwrap();

        let kw = serde_json::to_value(KeywordEntryJson {
            note_id: note_id.letters(),
            keyword: "group".to_string(),
        })
        .unwrap();
        assert_eq!(kw, json!({ "note_id": "gir", "keyword": "group" }));

        let matched = serde_json::to_value(MatchedKeywordJson::from(MatchedKeywordResponse {
            note_id,
            matched_keyword: "group".to_string(),
            score: 0.05,
        }))
        .unwrap();
        assert_eq!(
            matched,
            json!({ "note_id": "gir", "matched_keyword": "group", "score": 0.05 })
        );

        let link = serde_json::to_value(LinkJson::from(NoteLink {
            parent_note_id: note_id,
            linked_note_id: Some(linked_id),
            order: 1,
            searched_keyword: "set".to_string(),
            matched_keyword: Some("set".to_string()),
            score: Some(0.0),
            relation: LinkRelation::Prerequisite,
            linked_parser_name: None,
        }))
        .unwrap();
        assert_eq!(link["parent_note_id"], "gir");
        assert_eq!(link["linked_note_id"], "abc");
        assert_eq!(link["relation"], "prerequisite");

        let ts = Utc.with_ymd_and_hms(2026, 11, 28, 12, 0, 0).unwrap();
        let tag = serde_json::to_value(TagJson::from(TagResponse {
            id: 7,
            name: "math".to_string(),
            description: "Mathematics".to_string(),
            query: None,
            auto_delete: false,
            reschedule: true,
            created_at: ts,
            updated_at: ts,
        }))
        .unwrap();
        assert_eq!(tag["created_at"], "2026-11-28T12:00:00Z");
        assert_eq!(tag["updated_at"], "2026-11-28T12:00:00Z");
    }
}
