//! Direct import of Anki packages, of decks (`.apkg`) or a whole collection (`.colpkg`), without
//! a running Anki or `AnkiConnect`.
//!
//! Supports:
//! - Anki 2.0 (`collection.anki2`, including spares' own `--format apkg` exports), Anki 2.1
//!   (`collection.anki21`), and Anki 23.10+ (`collection.anki21b`).
//! - **Cloze** note types (`{{c1::answer}}` and `{{c1::answer::hint}}`), **Basic**, **Basic
//!   (and reversed card)**, **Basic (optional reversed card)**, **Basic (type in the answer)**,
//!   **Image Occlusion** (see `apkg_occlusion`), and custom multi-field note types. Fields become
//!   Markdown as `apkg_fields` says.
//! - Embedded images (`<img src="...">`) and audio (`[sound:...]`), stored in the collection's
//!   media directory under spares' content-hashed names so they sync across devices.
//! - Deck hierarchy mapped to hierarchical tags (`Parent::Child` -> `Parent:Child`), a filtered
//!   deck's cards by their home deck, Anki tags (`a::b` -> `a:b`), flags, suspended and buried
//!   cards, when notes were created, and optional review history / scheduling replay
//!   (`with_history`): each card is due the day it was in Anki, and one reset there is new.
//! - Deck options and preferences, as spares' settings (`with_settings`, see `apkg_settings`), and
//!   the desired retention they give cards.
//!
//! An import is one undo, and all or nothing: if it fails partway, what it imported is undone. A
//! dry run counts what it would import. Notes keep their Anki note's id and guid in their custom
//! data ([`ANKI_APKG_NOTE_ID_KEY`], [`ANKI_GUID_KEY`]), and importing a package again leaves out
//! the notes it imported before.

use serde::Deserialize;
use serde::Serialize;

fn default_true() -> bool {
    true
}

/// Options for importing an Anki `.apkg` archive.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is an independent option"
)]
pub struct ImportApkgOptions {
    /// Replay each card's Anki review history, and keep its desired retention. When `false`,
    /// every imported card starts as new. Either way, a card keeps its flag, and is suspended or
    /// buried if it was in Anki.
    #[serde(default = "default_true")]
    pub with_history: bool,
    /// Optional tag added to every imported note (e.g. `"imported:anki"`).
    #[serde(default)]
    pub tag: Option<String>,
    /// Carry Anki's deck options over as presets and, for a whole collection, its preferences
    /// (see `apkg_settings`). Settings the collection has are never changed.
    #[serde(default = "default_true")]
    pub with_settings: bool,
    /// Whether the package is a whole Anki collection (`.colpkg`) rather than decks of one, so its
    /// settings for all of them are carried over too.
    #[serde(default)]
    pub collection: bool,
    /// Parse the package and return counts without writing notes, media, or reviews.
    #[serde(default)]
    pub dry_run: bool,
}

impl Default for ImportApkgOptions {
    fn default() -> Self {
        Self {
            with_history: true,
            tag: None,
            with_settings: true,
            collection: false,
            dry_run: false,
        }
    }
}

/// Summary returned after importing (or previewing) an Anki `.apkg` archive.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct ImportApkgResponse {
    pub note_count: usize,
    pub card_count: usize,
    pub review_count: usize,
    pub media_count: usize,
    pub skipped_notes: usize,
    /// Notes left out because the collection has them already: imported from a package before,
    /// by their Anki guid ([`ANKI_GUID_KEY`])
    #[serde(default)]
    pub duplicate_notes: usize,
    /// The notes it made, which the server renders after it
    #[serde(default)]
    pub note_ids: Vec<crate::model::NoteId>,
    pub parsers_added: Vec<String>,
    pub event_ids: Vec<i64>,
    pub warnings: Vec<String>,
    /// The settings it set from Anki's, as `key = value`
    #[serde(default)]
    pub settings_set: Vec<String>,
    /// The settings it left as they were, which Anki has another value for
    #[serde(default)]
    pub settings_kept: Vec<String>,
    /// Anki's settings spares has no place for
    #[serde(default)]
    pub settings_notes: Vec<String>,
}

/// Where an imported note keeps the id of the Anki note it was made from, in its custom data.
///
/// Not `anki-note-id` ([`crate::notes_vcs::anki::ANKI_NOTE_ID_KEY`]), which links a note to the
/// Anki collection the notes repository's `anki` branch follows: a package's notes are copies,
/// which that Anki may not have, and with that key the branch would take them for notes deleted
/// there.
pub const ANKI_APKG_NOTE_ID_KEY: &str = "anki-apkg-note-id";

/// Where an imported note keeps its Anki note's guid, which stays the same across collections
/// and exports, so importing a package again leaves out the notes it imported before.
pub const ANKI_GUID_KEY: &str = "anki-guid";

#[cfg(not(target_family = "wasm"))]
mod native {
    use std::collections::BTreeMap;
    use std::collections::HashMap;
    use std::collections::HashSet;
    use std::io::Cursor;
    use std::io::Read;
    use std::path::Path;

    use chrono::DateTime;
    use chrono::Utc;
    use serde_json::Map;
    use serde_json::Value;
    use sqlx::FromRow;
    use sqlx::SqlitePool;
    use sqlx::sqlite::SqliteConnectOptions;
    use sqlx::sqlite::SqlitePoolOptions;
    use zip::ZipArchive;

    use super::ImportApkgOptions;
    use super::ImportApkgResponse;
    use crate::AdapterErrorKind;
    use crate::Error;
    use crate::LibraryError;
    use crate::adapters::impls::anki::ANKI_ADAPTER_NAME;
    use crate::adapters::impls::anki::apkg_fields::FieldContext;
    use crate::adapters::impls::anki::apkg_fields::field_to_markdown;
    use crate::adapters::impls::anki::apkg_occlusion;
    use crate::adapters::impls::anki::apkg_settings;
    use crate::adapters::impls::anki::apkg_settings::AnkiSettings;
    use crate::adapters::impls::anki::apkg_settings::DeckNode;
    use crate::adapters::impls::anki::apkg_settings::SettingsReport;
    use crate::adapters::impls::anki::database::parse_anki_revlog_rows;
    use crate::adapters::impls::anki::types::DbRevLogRow;
    use crate::api::card::forget_card;
    use crate::api::card::update_cards;
    use crate::api::note::create_notes;
    use crate::api::note::share_bundle::parser_id;
    use crate::api::review::submit_study_action;
    use crate::api::undo::undo_event;
    use crate::helpers::get_or_compile_regex;
    use crate::helpers::study_date;
    use crate::model::Card;
    use crate::model::DEFAULT_DESIRED_RETENTION;
    use crate::model::NEW_CARD_STATE;
    use crate::parsers::BackReveal;
    use crate::parsers::get_all_parsers;
    use crate::parsers::image_occlusion::ConstructImageOcclusionType;
    use crate::parsers::image_occlusion::ImageOcclusionData;
    use crate::parsers::image_occlusion::back_emphasis_image_occlusion_default;
    use crate::parsers::tts::TtsSetting;
    use crate::schema::card::CardsSelector;
    use crate::schema::card::SpecialStateUpdate;
    use crate::schema::card::UpdateCardsRequest;
    use crate::schema::note::CreateNoteRequest;
    use crate::schema::note::CreateNotesRequest;
    use crate::schema::note::UpdateTags;
    use crate::schema::review::RatingSubmission;
    use crate::schema::review::StudyAction;
    use crate::schema::review::SubmitStudyActionRequest;
    use crate::schema::undo::UndoEventRequest;
    use crate::sync::media::MediaKind;
    use crate::sync::media::store_media;

    /// Maximum decompressed SQLite size read from an `.apkg` archive (1 GiB).
    const MAX_APKG_DB_SIZE: u64 = 1024 * 1024 * 1024;
    /// Maximum single media file size extracted from an `.apkg` archive (64 MiB).
    const MAX_APKG_MEDIA_FILE_SIZE: u64 = 64 * 1024 * 1024;
    /// Maximum total extracted media bytes per `.apkg` archive (2 GiB).
    const MAX_APKG_TOTAL_MEDIA_SIZE: u64 = 2 * 1024 * 1024 * 1024;
    const HASH_PREFIX_LEN: usize = 12;

    pub(in crate::adapters::impls::anki) fn adapter_error(msg: impl Into<String>) -> Error {
        Error::Library(LibraryError::Adapter(AdapterErrorKind::Custom {
            adapter_name: ANKI_ADAPTER_NAME.to_string(),
            error: msg.into(),
        }))
    }

    /// What an Anki note type makes, as far as spares reads it.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(super) enum ModelKind {
        /// Front and back fields, such as Basic and its variants, and custom note types
        Normal,
        /// `{{c1::...}}` clozes in its first field
        Cloze,
        /// Anki 23.10+'s Image Occlusion: shapes in its first field, the image in its second
        ImageOcclusion,
    }

    /// Whether a note type of front and back fields has a card asking the back for the front.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(super) enum Reverse {
        No,
        Always,
        /// Only if this field (by index) isn't empty, as Basic (optional reversed card)'s
        /// `{{#Add Reverse}}...{{/Add Reverse}}` template
        IfField(usize),
    }

    #[derive(Clone, Debug)]
    pub(super) struct AnkiModel {
        pub(super) name: String,
        pub(super) kind: ModelKind,
        pub(super) is_typed: bool,
        pub(super) reverse: Reverse,
        /// Its card templates' front sides
        pub(super) templates: usize,
    }

    /// Anki's `OriginalStockKind` of Image Occlusion, kept in a note type's config
    const STOCK_KIND_IMAGE_OCCLUSION: u64 = 6;

    impl AnkiModel {
        /// The note type `name` with fields `field_names` and card templates whose front sides
        /// are `qfmts`, which Anki marks as a cloze type if `is_cloze`, and whose original stock
        /// kind is `stock_kind`.
        pub(super) fn new(
            name: &str,
            is_cloze: bool,
            stock_kind: u64,
            field_names: &[String],
            qfmts: &[String],
        ) -> Self {
            let is_image_occlusion = stock_kind == STOCK_KIND_IMAGE_OCCLUSION
                || (qfmts.iter().any(|q| q.contains("{{cloze:Occlusion}}"))
                    && field_names.first().is_some_and(|f| f == "Occlusion"));
            let kind = if is_image_occlusion {
                ModelKind::ImageOcclusion
            } else if is_cloze || qfmts.iter().any(|q| q.contains("{{cloze:")) {
                ModelKind::Cloze
            } else {
                ModelKind::Normal
            };
            let reverse = match (kind, qfmts) {
                (ModelKind::Normal, [first, second, ..]) => {
                    // A field the second card is conditional on, and the first isn't
                    let condition = get_or_compile_regex(r"\{\{#([^}]+)\}\}")
                        .ok()
                        .and_then(|re| re.captures(second).ok().flatten())
                        .and_then(|caps| caps.get(1).map(|m| m.as_str().trim().to_string()))
                        .filter(|field| !first.contains(&format!("{{{{#{field}}}}}")));
                    match condition.and_then(|c| field_names.iter().position(|f| *f == c)) {
                        Some(index) => Reverse::IfField(index),
                        None => Reverse::Always,
                    }
                }
                _ => Reverse::No,
            };
            Self {
                name: name.to_string(),
                kind,
                is_typed: qfmts.iter().any(|q| q.contains("{{type:")),
                reverse,
                templates: qfmts.len(),
            }
        }
    }

    #[derive(Debug, FromRow)]
    struct ApkgNoteRow {
        id: i64,
        guid: String,
        mid: i64,
        flds: String,
        tags: String,
    }

    #[derive(Debug, FromRow)]
    struct ApkgCardRow {
        id: i64,
        nid: i64,
        did: i64,
        /// The home deck of a card in a filtered deck, else 0
        odid: i64,
        ord: i64,
        /// 0 new, 1 learning, 2 review, 3 relearning
        r#type: i64,
        queue: i64,
        /// Of a review card, the day it is due, counted from the collection's first
        due: i64,
        /// `due` before the card was in a filtered deck, else 0
        odue: i64,
        flags: i64,
        data: String,
    }

    impl ApkgCardRow {
        /// Its deck, or its home deck if it is in a filtered deck
        fn home_deck(&self) -> i64 {
            if self.odid == 0 { self.did } else { self.odid }
        }

        /// The day it is due, counted from the collection's first, if it is in review
        fn review_day(&self) -> Option<i64> {
            (self.r#type == 2).then_some(if self.odid != 0 && self.odue != 0 {
                self.odue
            } else {
                self.due
            })
        }
    }

    struct ExtractedApkg {
        db_bytes: Vec<u8>,
        /// Original Anki filename -> (zip entry name, whether bytes are zstd-compressed)
        media_index: HashMap<String, (String, bool)>,
    }

    /// Reads the SQLite database and media index from `.apkg` zip bytes.
    fn extract_apkg_index(bytes: &[u8]) -> Result<ExtractedApkg, Error> {
        let mut zip = ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| adapter_error(format!("Not a valid .apkg zip archive: {e}")))?;

        let has_entry = |zip: &mut ZipArchive<Cursor<&[u8]>>, name: &str| zip.by_name(name).is_ok();

        let (db_bytes, is_zstd_format) = if has_entry(&mut zip, "collection.anki21b") {
            let compressed = read_zip_entry(&mut zip, "collection.anki21b", MAX_APKG_DB_SIZE)?;
            match decompress_zstd(&compressed, MAX_APKG_DB_SIZE) {
                Ok(db) => (db, true),
                // Anki writes a `collection.anki2` beside `collection.anki21b` too, but it only
                // holds a note telling older versions to update, so it is no fallback.
                Err(zstd_err) if has_entry(&mut zip, "collection.anki21") => {
                    log::info!(
                        "Reading collection.anki21, as collection.anki21b failed: {zstd_err}"
                    );
                    (
                        read_zip_entry(&mut zip, "collection.anki21", MAX_APKG_DB_SIZE)?,
                        false,
                    )
                }
                Err(zstd_err) => {
                    return Err(adapter_error(format!(
                        "Failed to read the package's collection.anki21b, which should be \
                         zstd-compressed ({zstd_err}). Export it from Anki again, or with \
                         \"Support older Anki versions\" enabled."
                    )));
                }
            }
        } else if has_entry(&mut zip, "collection.anki21") {
            (
                read_zip_entry(&mut zip, "collection.anki21", MAX_APKG_DB_SIZE)?,
                false,
            )
        } else if has_entry(&mut zip, "collection.anki2") {
            (
                read_zip_entry(&mut zip, "collection.anki2", MAX_APKG_DB_SIZE)?,
                false,
            )
        } else {
            return Err(adapter_error(
                "Archive has no collection.anki2, collection.anki21, or collection.anki21b",
            ));
        };

        let mut media_index = HashMap::new();
        if has_entry(&mut zip, "media") {
            let media_raw = read_zip_entry(&mut zip, "media", 64 * 1024 * 1024)?;
            let media_entries = if is_zstd_format
                && media_raw.starts_with(&[0x28, 0xB5, 0x2F, 0xFD])
            {
                let decoded = decompress_zstd(&media_raw, 64 * 1024 * 1024)?;
                parse_media_protobuf(&decoded)
            } else if let Ok(map) = serde_json::from_slice::<HashMap<String, String>>(&media_raw) {
                map
            } else if media_raw.starts_with(&[0x28, 0xB5, 0x2F, 0xFD]) {
                let decoded = decompress_zstd(&media_raw, 64 * 1024 * 1024)?;
                parse_media_protobuf(&decoded)
            } else {
                HashMap::new()
            };
            for (idx, filename) in media_entries {
                media_index.insert(filename, (idx, is_zstd_format));
            }
        }

        Ok(ExtractedApkg {
            db_bytes,
            media_index,
        })
    }

    fn read_zip_entry(
        zip: &mut ZipArchive<Cursor<&[u8]>>,
        name: &str,
        limit: u64,
    ) -> Result<Vec<u8>, Error> {
        let entry = zip
            .by_name(name)
            .map_err(|e| adapter_error(format!("Missing `{name}` in .apkg: {e}")))?;
        let mut out = Vec::new();
        entry
            .take(limit + 1)
            .read_to_end(&mut out)
            .map_err(|e| Error::Io {
                description: format!("Failed to read `{name}` from .apkg"),
                source: e,
            })?;
        if out.len() as u64 > limit {
            return Err(adapter_error(format!(
                "`{name}` in .apkg exceeds the {} MiB limit",
                limit / (1024 * 1024)
            )));
        }
        Ok(out)
    }

    fn decompress_zstd(input: &[u8], limit: u64) -> Result<Vec<u8>, Error> {
        let failed = |e: &dyn std::fmt::Display| adapter_error(format!("Not valid zstd: {e}"));
        let mut rest = input;
        let mut out = Vec::new();
        // A file may have several frames, one after another
        while !rest.is_empty() {
            let mut decoder =
                ruzstd::decoding::StreamingDecoder::new(&mut rest).map_err(|e| failed(&e))?;
            let left = (limit + 1).saturating_sub(out.len() as u64);
            decoder
                .by_ref()
                .take(left)
                .read_to_end(&mut out)
                .map_err(|e| failed(&e))?;
            if out.len() as u64 > limit {
                return Err(adapter_error(format!(
                    "Decompressed .apkg entry exceeds {} MiB limit",
                    limit / (1024 * 1024)
                )));
            }
        }
        Ok(out)
    }

    /// A field of a protobuf message, as [`proto_fields`] reads it.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub(in crate::adapters::impls::anki) enum ProtoValue<'a> {
        Varint(u64),
        /// A string, bytes or a message
        Bytes(&'a [u8]),
        /// A 32-bit number, such as a float, little-endian
        Fixed32([u8; 4]),
        /// A 64-bit number, which nothing here reads
        Fixed64,
    }

    /// The top-level fields of the protobuf message `buf`, as (field number, value), in order.
    /// Stops at the first malformed field, keeping those before it.
    pub(in crate::adapters::impls::anki) fn proto_fields(buf: &[u8]) -> Vec<(u64, ProtoValue<'_>)> {
        fn read_varint(buf: &[u8], pos: &mut usize) -> Option<u64> {
            let mut result = 0u64;
            let mut shift = 0u32;
            while *pos < buf.len() && shift < 64 {
                let b = buf[*pos];
                *pos += 1;
                result |= u64::from(b & 0x7F) << shift;
                if b & 0x80 == 0 {
                    return Some(result);
                }
                shift += 7;
            }
            None
        }
        fn take<'a>(buf: &'a [u8], pos: &mut usize, len: usize) -> Option<&'a [u8]> {
            let end = pos.checked_add(len)?;
            let bytes = buf.get(*pos..end)?;
            *pos = end;
            Some(bytes)
        }

        let mut fields = Vec::new();
        let mut pos = 0;
        while pos < buf.len() {
            let Some(tag) = read_varint(buf, &mut pos) else {
                break;
            };
            let value = match tag & 0x7 {
                0 => read_varint(buf, &mut pos).map(ProtoValue::Varint),
                1 => take(buf, &mut pos, 8).map(|_| ProtoValue::Fixed64),
                2 => read_varint(buf, &mut pos)
                    .and_then(|len| usize::try_from(len).ok())
                    .and_then(|len| take(buf, &mut pos, len))
                    .map(ProtoValue::Bytes),
                5 => take(buf, &mut pos, 4)
                    .and_then(|bytes| bytes.try_into().ok())
                    .map(ProtoValue::Fixed32),
                _ => None,
            };
            let Some(value) = value else {
                break;
            };
            fields.push((tag >> 3, value));
        }
        fields
    }

    /// The varint field `number` of the protobuf message `buf`, 0 (proto3's default) if absent.
    fn proto_varint(buf: &[u8], number: u64) -> u64 {
        proto_fields(buf)
            .into_iter()
            .rev()
            .find_map(|(n, value)| match value {
                ProtoValue::Varint(v) if n == number => Some(v),
                _ => None,
            })
            .unwrap_or(0)
    }

    /// The string field `number` of the protobuf message `buf`, if present.
    fn proto_string(buf: &[u8], number: u64) -> Option<String> {
        proto_fields(buf)
            .into_iter()
            .rev()
            .find_map(|(n, value)| match value {
                ProtoValue::Bytes(bytes) if n == number => {
                    Some(String::from_utf8_lossy(bytes).into_owned())
                }
                _ => None,
            })
    }

    /// Decodes Anki 23.10+'s protobuf `MediaEntries { repeated MediaEntry entries = 1; }`
    /// where `MediaEntry { string name = 1; ... }`, returning index string -> filename.
    pub(super) fn parse_media_protobuf(bytes: &[u8]) -> HashMap<String, String> {
        let mut map = HashMap::new();
        let entries = proto_fields(bytes)
            .into_iter()
            .filter_map(|(n, value)| match value {
                ProtoValue::Bytes(entry) if n == 1 => Some(entry),
                _ => None,
            });
        for (idx, entry) in entries.enumerate() {
            if let Some(name) = proto_string(entry, 1) {
                map.insert(idx.to_string(), name);
            }
        }
        map
    }

    /// Whether the collection has the table `name`: Anki 2.1.28+ keeps note types and decks in
    /// tables of their own (`notetypes`, `fields`, `templates`, `decks`), older versions as JSON
    /// in `col`.
    pub(in crate::adapters::impls::anki) async fn has_table(
        pool: &SqlitePool,
        name: &str,
    ) -> Result<bool, Error> {
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?",
        )
        .bind(name)
        .fetch_one(pool)
        .await
        .map(|count| count > 0)
        .map_err(|e| Error::Sqlx { source: e })
    }

    async fn load_models(pool: &SqlitePool) -> Result<HashMap<i64, AnkiModel>, Error> {
        let sqlx_error = |e| Error::Sqlx { source: e };
        if has_table(pool, "notetypes").await? {
            let notetypes: Vec<(i64, String, Vec<u8>)> =
                sqlx::query_as("SELECT id, name, config FROM notetypes")
                    .fetch_all(pool)
                    .await
                    .map_err(sqlx_error)?;
            let mut models = HashMap::new();
            for (id, name, config) in notetypes {
                let field_names: Vec<String> =
                    sqlx::query_scalar("SELECT name FROM fields WHERE ntid = ? ORDER BY ord")
                        .bind(id)
                        .fetch_all(pool)
                        .await
                        .map_err(sqlx_error)?;
                let template_configs: Vec<Vec<u8>> =
                    sqlx::query_scalar("SELECT config FROM templates WHERE ntid = ? ORDER BY ord")
                        .bind(id)
                        .fetch_all(pool)
                        .await
                        .map_err(sqlx_error)?;
                // `Notetype.Config`: `kind` (1, `KIND_CLOZE` = 1), `original_stock_kind` (9).
                // `Notetype.Template.Config`: `q_format` (1).
                let qfmts: Vec<String> = template_configs
                    .iter()
                    .map(|c| proto_string(c, 1).unwrap_or_default())
                    .collect();
                let model = AnkiModel::new(
                    &name,
                    proto_varint(&config, 1) == 1,
                    proto_varint(&config, 9),
                    &field_names,
                    &qfmts,
                );
                models.insert(id, model);
            }
            return Ok(models);
        }

        let raw: String = sqlx::query_scalar("SELECT models FROM col")
            .fetch_one(pool)
            .await
            .map_err(sqlx_error)?;
        let parsed: Map<String, Value> = serde_json::from_str(&raw).unwrap_or_default();
        let mut models = HashMap::new();
        for (id_str, model) in parsed {
            let Ok(id) = id_str.parse::<i64>() else {
                continue;
            };
            let name = model
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let strings = |key: &str, inner: &str| -> Vec<String> {
                model
                    .get(key)
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|t| {
                        t.get(inner)
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string()
                    })
                    .collect()
            };
            let model = AnkiModel::new(
                name,
                model.get("type").and_then(Value::as_i64) == Some(1),
                model
                    .get("originalStockKind")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                &strings("flds", "name"),
                &strings("tmpls", "qfmt"),
            );
            models.insert(id, model);
        }
        Ok(models)
    }

    async fn load_decks(pool: &SqlitePool) -> Result<HashMap<i64, DeckNode>, Error> {
        if has_table(pool, "decks").await? {
            let rows: Vec<(i64, String, Vec<u8>)> =
                sqlx::query_as("SELECT id, name, kind FROM decks")
                    .fetch_all(pool)
                    .await
                    .map_err(|e| Error::Sqlx { source: e })?;
            return Ok(rows
                .into_iter()
                .map(|(id, name, kind)| {
                    // `Deck.kind` is a oneof of `normal` (1) and `filtered` (2), and a name's
                    // levels are separated by `\x1f`.
                    let kind = proto_fields(&kind);
                    let normal = kind.iter().find_map(|(n, value)| match value {
                        ProtoValue::Bytes(bytes) if *n == 1 => Some(proto_fields(bytes)),
                        _ => None,
                    });
                    let field = |number: u64| {
                        let fields = normal.as_deref().unwrap_or_default();
                        fields
                            .iter()
                            .find_map(|(n, v)| (*n == number).then_some(*v))
                    };
                    // `Deck.Normal`: `config_id` (1), `review_limit` (6), `new_limit` (7) and
                    // `desired_retention` (10), the last three only if the deck has its own
                    let int = |number: u64| match field(number) {
                        Some(ProtoValue::Varint(v)) => Some(v),
                        _ => None,
                    };
                    let limit = |number: u64| int(number).and_then(|v| u32::try_from(v).ok());
                    let deck = DeckNode {
                        name: name.replace('\u{1f}', "::"),
                        is_filtered: kind.iter().any(|(n, _)| *n == 2),
                        options_id: int(1).and_then(|v| i64::try_from(v).ok()).unwrap_or(1),
                        new_limit: limit(7),
                        review_limit: limit(6),
                        desired_retention: match field(10) {
                            Some(ProtoValue::Fixed32(bytes)) => {
                                apkg_settings::valid_retention(f64::from(f32::from_le_bytes(bytes)))
                            }
                            _ => None,
                        },
                    };
                    (id, deck)
                })
                .collect());
        }
        let raw: String = sqlx::query_scalar("SELECT decks FROM col")
            .fetch_one(pool)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
        let parsed: Map<String, Value> = serde_json::from_str(&raw).unwrap_or_default();
        let mut decks = HashMap::new();
        for (id_str, deck) in parsed {
            if let (Ok(id), Some(name)) = (
                id_str.parse::<i64>(),
                deck.get("name").and_then(Value::as_str),
            ) {
                let int = |key: &str| deck.get(key).and_then(Value::as_i64);
                let limit = |key: &str| int(key).and_then(|v| u32::try_from(v).ok());
                decks.insert(
                    id,
                    DeckNode {
                        name: name.to_string(),
                        is_filtered: int("dyn").unwrap_or(0) != 0,
                        options_id: int("conf").unwrap_or(1),
                        new_limit: limit("newLimit"),
                        review_limit: limit("reviewLimit"),
                        desired_retention: deck
                            .get("desiredRetention")
                            .and_then(Value::as_f64)
                            // A percentage in some versions
                            .map(|dr| if dr > 1.0 { dr / 100.0 } else { dr })
                            .and_then(apkg_settings::valid_retention),
                    },
                );
            }
        }
        Ok(decks)
    }

    pub(in crate::adapters::impls::anki) fn normalize_tag(raw: &str) -> Option<String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        let parts: Vec<String> = trimmed
            .replace('\u{1f}', "::")
            .split("::")
            .map(|seg| seg.split_whitespace().collect::<Vec<_>>().join("-"))
            .filter(|seg| !seg.is_empty())
            .collect();
        if parts.is_empty() {
            None
        } else {
            Some(parts.join(":"))
        }
    }

    struct MediaStore<'a> {
        zip: ZipArchive<Cursor<&'a [u8]>>,
        index: &'a HashMap<String, (String, bool)>,
        stored: HashMap<(MediaKind, String), String>,
        total_bytes: u64,
        dry_run: bool,
        warnings: Vec<String>,
        /// Media warned about already
        warned: HashSet<String>,
        /// Image occlusions stored, each an image and its clozes SVG
        occlusions: usize,
    }

    impl FieldContext for MediaStore<'_> {
        fn media(&mut self, kind: MediaKind, name: &str) -> Option<String> {
            self.resolve(kind, name)
        }

        fn warn(&mut self, warning: String) {
            self.warnings.push(warning);
        }
    }

    impl MediaStore<'_> {
        /// Warns about `name` once, however many notes name it
        fn warn_once(&mut self, name: &str, warning: String) {
            if self.warned.insert(name.to_string()) {
                self.warnings.push(warning);
            }
        }

        fn resolve(&mut self, kind: MediaKind, original_name: &str) -> Option<String> {
            let key = (kind, original_name.to_string());
            if let Some(path) = self.stored.get(&key) {
                return Some(path.clone());
            }
            let bytes = self.read(original_name)?;
            let Some(hashed_name) = hashed_media_name(original_name, &bytes) else {
                self.warn_once(
                    original_name,
                    format!(
                        "Skipped media `{original_name}`: spares stores media by their extension, \
                         and it has none"
                    ),
                );
                return None;
            };
            let stored_path = if self.dry_run {
                hashed_name
            } else {
                match store_media(kind, &hashed_name, &bytes) {
                    Ok(path) => crate::parsers::media_paths::to_portable_media_path(&path)
                        .unwrap_or(path)
                        .display()
                        .to_string(),
                    Err(e) => {
                        self.warnings
                            .push(format!("Skipped media `{original_name}`: {e}"));
                        return None;
                    }
                }
            };
            self.stored.insert(key, stored_path.clone());
            Some(stored_path)
        }

        /// The bytes of the package's media file `original_name`, counted towards the package's
        /// limit. Warns if it can't.
        fn read(&mut self, original_name: &str) -> Option<Vec<u8>> {
            // As named, or percent-encoded as some add-ons write names
            let decoded = percent_decode(original_name);
            let Some((entry_name, is_zstd)) = self
                .index
                .get(original_name)
                .or_else(|| decoded.as_deref().and_then(|name| self.index.get(name)))
                .cloned()
            else {
                self.warn_once(
                    original_name,
                    format!("Media `{original_name}` is named by a note but isn't in the package"),
                );
                return None;
            };
            let raw = match read_zip_entry(&mut self.zip, &entry_name, MAX_APKG_MEDIA_FILE_SIZE) {
                Ok(b) => b,
                Err(e) => {
                    self.warnings
                        .push(format!("Skipped media `{original_name}`: {e}"));
                    return None;
                }
            };
            let bytes = if is_zstd && raw.starts_with(&[0x28, 0xB5, 0x2F, 0xFD]) {
                match decompress_zstd(&raw, MAX_APKG_MEDIA_FILE_SIZE) {
                    Ok(b) => b,
                    Err(e) => {
                        self.warnings
                            .push(format!("Skipped media `{original_name}`: {e}"));
                        return None;
                    }
                }
            } else {
                raw
            };
            self.total_bytes = self.total_bytes.saturating_add(bytes.len() as u64);
            if self.total_bytes > MAX_APKG_TOTAL_MEDIA_SIZE {
                self.warnings.push(format!(
                    "Skipped media `{original_name}`: package media exceeds 2 GiB limit"
                ));
                return None;
            }
            Some(bytes)
        }
    }

    /// `name` with its `%XX` escapes decoded, if it has any and they are UTF-8
    pub(super) fn percent_decode(name: &str) -> Option<String> {
        if !name.contains('%') {
            return None;
        }
        let bytes = name.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%'
                && let Some(hex) = bytes.get(i + 1..i + 3)
                && let Ok(hex) = std::str::from_utf8(hex)
                && let Ok(byte) = u8::from_str_radix(hex, 16)
            {
                out.push(byte);
                i += 3;
            } else {
                out.push(bytes[i]);
                i += 1;
            }
        }
        String::from_utf8(out).ok()
    }

    pub(super) fn hashed_media_name(original: &str, bytes: &[u8]) -> Option<String> {
        let path = Path::new(original);
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        let raw_stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("media");
        let sanitized: String = raw_stem
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();
        let stem = sanitized.trim_matches('-');
        let stem = if stem.is_empty() { "media" } else { stem };
        let stem = &stem[..stem.len().min(48)];
        let hash = blake3::hash(bytes).to_hex();
        Some(format!("{stem}-{}.{ext}", &hash[..HASH_PREFIX_LEN]))
    }

    struct ConvertedNote {
        anki_note_id: i64,
        request: CreateNoteRequest,
        /// Maps Anki `card.ord` -> spares 1-based card order.
        ord_to_order: HashMap<i64, u32>,
        /// How many cards it has, if its text can't say: an image occlusion in a dry run, whose
        /// files aren't stored
        expected_cards: Option<usize>,
    }

    /// The text of an image occlusion note, the cards of its Anki card ords, and how many cards it
    /// has in a dry run
    type OcclusionNote = (String, HashMap<i64, u32>, Option<usize>);

    /// An Anki Image Occlusion note's text (see [`super::apkg_occlusion`]), the cards of its
    /// Anki card ords, and how many cards it has in a dry run. Its fields are Occlusion, Image,
    /// Header, Back Extra and Comments.
    fn image_occlusion_note(
        anki_id: i64,
        raw_fields: &[&str],
        fields: &[String],
        media: &mut MediaStore<'_>,
    ) -> Result<OcclusionNote, Skipped> {
        let skip = |why: &str| Skipped::Because(format!("Skipped Anki note {anki_id}: {why}"));
        let (shapes, warnings) = apkg_occlusion::parse_occlusions(raw_fields[0]);
        for warning in warnings {
            media.warn(format!("Anki note {anki_id}: {warning}"));
        }
        if shapes.is_empty() {
            return Err(skip("its image occlusion has no shapes"));
        }
        let img_re = get_or_compile_regex(r#"(?i)<img\b[^>]*?\bsrc\s*=\s*["']([^"']+)["']"#)
            .map_err(|e| skip(&e.to_string()))?;
        let src = raw_fields
            .get(1)
            .and_then(|field| img_re.captures(field).ok().flatten())
            .and_then(|caps| caps.get(1))
            .map(|m| crate::adapters::impls::anki::apkg_fields::decode_html_entities(m.as_str()))
            .ok_or_else(|| skip("its image occlusion has no image"))?;
        let bytes = media
            .read(&src)
            .ok_or_else(|| skip(&format!("its image `{src}` isn't in the package")))?;
        let (width, height) = image::ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .ok()
            .and_then(|reader| reader.into_dimensions().ok())
            .ok_or_else(|| skip(&format!("its image `{src}` can't be read")))?;
        let numbers = apkg_occlusion::numbers(&shapes);
        let ord_to_order: HashMap<i64, u32> = numbers
            .iter()
            .enumerate()
            .map(|(i, n)| (i64::from(*n) - 1, u32::try_from(i + 1).unwrap_or(u32::MAX)))
            .collect();

        let (snippet, expected_cards) = if media.dry_run {
            media.occlusions += 1;
            (String::new(), Some(numbers.len()))
        } else {
            let svg = apkg_occlusion::clozes_svg(&shapes, width, height);
            let (original_image_filepath, clozes_filepath) =
                crate::api::image_occlusion::store_image_occlusion_files(&bytes, &src, &svg)
                    .map_err(|e| skip(&e.to_string()))?;
            media.occlusions += 1;
            let data = ImageOcclusionData {
                original_image_filepath,
                clozes_filepath,
                front_conceal: apkg_occlusion::front_conceal(&shapes),
                back_reveal: BackReveal::image_occlusion_default(),
                back_emphasis: back_emphasis_image_occlusion_default(),
            };
            let parser = crate::parsers::find_parser("markdown", &get_all_parsers())
                .map_err(|e| skip(&e.to_string()))?;
            (
                parser.construct_image_occlusion(&data, ConstructImageOcclusionType::Note),
                None,
            )
        };
        // The header above the image, Back Extra and Comments below it
        let field = |i: usize| fields.get(i).map_or("", String::as_str);
        let data = [field(2), snippet.trim(), field(3), field(4)]
            .into_iter()
            .filter(|part| !part.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        Ok((data, ord_to_order, expected_cards))
    }

    /// Why a note of the package isn't imported
    enum Skipped {
        /// The note Anki writes into the `collection.anki2` of a package in a newer format, which
        /// tells older versions to update
        Placeholder,
        /// Said in a warning
        Because(String),
    }

    #[allow(clippy::too_many_lines)]
    fn convert_note(
        row: &ApkgNoteRow,
        model: Option<&AnkiModel>,
        note_cards: &[&ApkgCardRow],
        decks: &HashMap<i64, DeckNode>,
        extra_tag: Option<&str>,
        media: &mut MediaStore<'_>,
    ) -> Result<ConvertedNote, Skipped> {
        let raw_fields: Vec<&str> = row.flds.split('\u{1f}').collect();
        let raw_first = raw_fields.first().copied().unwrap_or_default();
        if raw_first.contains("Please update to the latest Anki version") {
            return Err(Skipped::Placeholder);
        }
        // A note of an unknown note type is a cloze note if it has Anki's clozes
        let is_cloze = match model {
            Some(model) => model.kind != ModelKind::Normal,
            None => get_or_compile_regex(r"\{\{c\d+::")
                .is_ok_and(|re| re.is_match(raw_first).unwrap_or(false)),
        };

        let mut fields = Vec::with_capacity(raw_fields.len());
        let mut tts_settings = Vec::new();
        let mut cloze_numbers = Vec::new();
        // An image occlusion's shapes and image are read by `image_occlusion_note`
        let is_occlusion = model.is_some_and(|m| m.kind == ModelKind::ImageOcclusion);
        for (i, raw) in raw_fields.iter().enumerate() {
            if is_occlusion && i < 2 {
                fields.push(String::new());
                continue;
            }
            let converted = field_to_markdown(raw, is_cloze && i == 0, media);
            if i == 0 {
                cloze_numbers.clone_from(&converted.cloze_numbers);
                if !converted.merged.is_empty() {
                    media.warn(format!(
                        "Anki note {}: the clozes c{} are inside math with another cloze in a way \
                         spares can't split, so they are part of that cloze's card",
                        row.id,
                        converted
                            .merged
                            .iter()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                            .join(", c")
                    ));
                }
            }
            fields.push(converted.text);
            tts_settings.extend(converted.tts);
        }
        let first_field = fields.first().map_or("", String::as_str);

        let mut expected_cards = None;
        let (note_data, ord_to_order) = if is_occlusion {
            let (data, map, count) = image_occlusion_note(row.id, &raw_fields, &fields, media)?;
            expected_cards = count;
            (data, map)
        } else if is_cloze {
            let mut body = first_field.to_string();
            let orders = cloze_numbers;
            if orders.is_empty() {
                return Err(Skipped::Because(format!(
                    "Skipped Anki note {}: its note type `{}` is a cloze type, but its first field \
                     has no clozes",
                    row.id,
                    model.map_or("?", |m| m.name.as_str())
                )));
            }
            let extras: Vec<&str> = fields
                .iter()
                .skip(1)
                .map(String::as_str)
                .filter(|s| !s.is_empty())
                .collect();
            if !extras.is_empty() {
                body.push_str("\n\n");
                body.push_str(&extras.join("\n\n"));
            }
            // `create_notes` normalizes cloze orders to 1, 2, ... in order of first appearance, so
            // Anki card `ord = cN - 1` maps to the 1-based position of `cN` in `orders`.
            let map: HashMap<i64, u32> = orders
                .into_iter()
                .enumerate()
                .map(|(idx, anki_c)| (i64::from(anki_c) - 1, u32::try_from(idx + 1).unwrap_or(1)))
                .collect();
            (body, map)
        } else {
            let front = first_field;
            let reverse = model.map_or(Reverse::No, |m| m.reverse);
            let condition_field = match reverse {
                Reverse::IfField(index) => Some(index),
                Reverse::No | Reverse::Always => None,
            };
            let back_parts: Vec<&str> = fields
                .iter()
                .enumerate()
                .skip(1)
                .filter(|(idx, s)| !s.is_empty() && Some(*idx) != condition_field)
                .map(|(_, s)| s.as_str())
                .collect();
            let back = back_parts.join("\n\n");
            if front.is_empty() && back.is_empty() {
                return Err(Skipped::Because(format!(
                    "Skipped Anki note {}: its fields are empty",
                    row.id
                )));
            }
            // Anki made the reverse card, or would: a package without scheduling may still have
            // every card
            let has_reverse = match reverse {
                Reverse::No => false,
                Reverse::Always => true,
                Reverse::IfField(index) => {
                    fields.get(index).is_some_and(|s| !s.is_empty())
                        || note_cards.iter().any(|c| c.ord > 0)
                }
            };
            let is_typed = model.is_some_and(|m| m.is_typed);
            if back.is_empty() {
                (format!("{{{{[o:1] {front} }}}}"), HashMap::from([(0, 1)]))
            } else if has_reverse {
                // `o:1` hides front (Anki's reversed card, ord 1); `o:2` hides back (Anki's
                // forward card, ord 0).
                let front_key = if is_typed { "o:1;t" } else { "o:1" };
                let back_key = if is_typed { "o:2;t" } else { "o:2" };
                (
                    format!("{{{{[{front_key}] {front} }}}}\n\n{{{{[{back_key}] {back} }}}}"),
                    HashMap::from([(0, 2), (1, 1)]),
                )
            } else {
                let back_key = if is_typed { "o:1;t" } else { "o:1" };
                (
                    format!("{front}\n\n{{{{[{back_key}] {back} }}}}"),
                    HashMap::from([(0, 1)]),
                )
            }
        };

        let mut tags: Vec<String> = Vec::new();
        let mut seen_tags: HashSet<String> = HashSet::new();
        let mut push_tag = |raw: &str| {
            if let Some(t) = normalize_tag(raw)
                && seen_tags.insert(t.clone())
            {
                tags.push(t);
            }
        };
        for raw_tag in row.tags.split_whitespace() {
            push_tag(raw_tag);
        }
        // Map deck names (skipping Default and spares) to tags. A card in a filtered deck is there
        // for a while, so its home deck counts.
        let mut deck_ids: Vec<i64> = note_cards.iter().map(|c| c.home_deck()).collect();
        deck_ids.sort_unstable();
        deck_ids.dedup();
        for did in deck_ids {
            if let Some(deck) = decks.get(&did)
                && !deck.is_filtered
                && !apkg_settings::is_untagged(&deck.name)
            {
                push_tag(&deck.name);
            }
        }
        if let Some(tag) = extra_tag {
            push_tag(tag);
        }

        let mut custom_data = Map::new();
        custom_data.insert(
            super::ANKI_APKG_NOTE_ID_KEY.to_string(),
            Value::String(row.id.to_string()),
        );
        if !row.guid.is_empty() {
            custom_data.insert(
                super::ANKI_GUID_KEY.to_string(),
                Value::String(row.guid.clone()),
            );
        }
        if let Some(tts) = tts_settings.first() {
            custom_data.insert(TtsSetting::KEY.to_string(), Value::String(tts.to_string()));
        }

        let all_suspended = !note_cards.is_empty() && note_cards.iter().all(|c| c.queue == -1);
        Ok(ConvertedNote {
            anki_note_id: row.id,
            request: CreateNoteRequest {
                data: note_data,
                keywords: Vec::new(),
                tags,
                is_suspended: all_suspended,
                custom_data,
            },
            ord_to_order,
            expected_cards,
        })
    }

    /// Imports an Anki `.apkg` archive into `db`.
    #[allow(clippy::too_many_lines)]
    pub async fn import_apkg(
        db: &SqlitePool,
        bytes: &[u8],
        options: &ImportApkgOptions,
        at: DateTime<Utc>,
    ) -> Result<ImportApkgResponse, Error> {
        let extracted = extract_apkg_index(bytes)?;

        // Write extracted SQLite DB to a temporary file so sqlx can open it cleanly.
        let temp_dir = std::env::temp_dir().join(format!(
            "spares-apkg-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&temp_dir).map_err(|e| Error::Io {
            description: format!("Failed to create {}", temp_dir.display()),
            source: e,
        })?;
        let db_path = temp_dir.join("collection.anki2");
        let write_res = std::fs::write(&db_path, &extracted.db_bytes).map_err(|e| Error::Io {
            description: format!("Failed to write {}", db_path.display()),
            source: e,
        });
        if let Err(e) = write_res {
            let _ = std::fs::remove_dir_all(&temp_dir);
            return Err(e);
        }

        let result =
            import_apkg_from_sqlite(db, &db_path, bytes, &extracted.media_index, options, at).await;
        let _ = std::fs::remove_dir_all(&temp_dir);
        result
    }

    #[allow(clippy::too_many_lines)]
    async fn import_apkg_from_sqlite(
        db: &SqlitePool,
        anki_db_path: &Path,
        zip_bytes: &[u8],
        media_index: &HashMap<String, (String, bool)>,
        options: &ImportApkgOptions,
        at: DateTime<Utc>,
    ) -> Result<ImportApkgResponse, Error> {
        // Anki's own collation, which the indexes of its newer tables name, so SQLite refuses to
        // read them without it
        let options_sqlite = SqliteConnectOptions::new()
            .filename(anki_db_path)
            .collation("unicase", |a: &str, b: &str| {
                a.to_lowercase().cmp(&b.to_lowercase())
            });
        let anki_pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options_sqlite)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;

        let models = load_models(&anki_pool).await?;
        let decks = load_decks(&anki_pool).await?;
        let settings = apkg_settings::load(&anki_pool).await?;

        let note_rows: Vec<ApkgNoteRow> =
            sqlx::query_as("SELECT id, guid, mid, flds, tags FROM notes ORDER BY id ASC")
                .fetch_all(&anki_pool)
                .await
                .map_err(|e| Error::Sqlx { source: e })?;
        let card_rows: Vec<ApkgCardRow> = sqlx::query_as(
            "SELECT id, nid, did, odid, ord, type, queue, due, odue, flags, data FROM cards ORDER BY nid ASC, ord ASC, id ASC",
        )
        .fetch_all(&anki_pool)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;

        let mut cards_by_note: HashMap<i64, Vec<&ApkgCardRow>> = HashMap::new();
        for card in &card_rows {
            cards_by_note.entry(card.nid).or_default().push(card);
        }

        let zip = ZipArchive::new(Cursor::new(zip_bytes))
            .map_err(|e| adapter_error(format!("Not a valid .apkg zip archive: {e}")))?;
        let mut media = MediaStore {
            zip,
            index: media_index,
            stored: HashMap::new(),
            total_bytes: 0,
            dry_run: options.dry_run,
            warnings: Vec::new(),
            warned: HashSet::new(),
            occlusions: 0,
        };

        let mut converted = Vec::new();
        let mut skipped_notes = 0usize;
        let mut placeholders = 0usize;
        let mut note_warnings = Vec::new();
        let mut warned_models = HashSet::new();
        // Notes a package imported before, which another import of it leaves out
        let imported_before: HashSet<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            r#"SELECT json_extract(custom_data, '$."{key}"') FROM note
               WHERE json_extract(custom_data, '$."{key}"') IS NOT NULL"#,
            key = super::ANKI_GUID_KEY,
        )))
        .fetch_all(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?
        .into_iter()
        .collect();
        let mut duplicate_notes = 0usize;
        for row in &note_rows {
            if !row.guid.is_empty() && imported_before.contains(&row.guid) {
                duplicate_notes += 1;
                continue;
            }
            let note_cards = cards_by_note.get(&row.id).map_or(&[][..], Vec::as_slice);
            let model = models.get(&row.mid);
            if let Some(model) = model
                && model.kind == ModelKind::Normal
                && model.templates > 2
                && warned_models.insert(row.mid)
            {
                note_warnings.push(format!(
                    "The note type `{}` has {} card templates, and spares makes at most two cards \
                     of its notes: their first field as the front and the others as the back, \
                     and the reverse",
                    model.name, model.templates
                ));
            }
            match convert_note(
                row,
                model,
                note_cards,
                &decks,
                options.tag.as_deref(),
                &mut media,
            ) {
                Ok(note) => converted.push(note),
                Err(Skipped::Placeholder) => placeholders += 1,
                Err(Skipped::Because(warning)) => {
                    skipped_notes += 1;
                    note_warnings.push(warning);
                }
            }
        }
        if placeholders > 0 && placeholders == note_rows.len() {
            anki_pool.close().await;
            return Err(adapter_error(
                "This .apkg only holds Anki's note asking to update Anki: the notes are in a \
                 collection file spares can't read. Export the deck again from Anki with \
                 \"Support older Anki versions\" enabled.",
            ));
        }

        let media_count = media.stored.len() + media.occlusions;
        let mut warnings = note_warnings;
        warnings.extend(media.warnings);
        let all_parsers = get_all_parsers();
        // Notes whose text makes no cards are left out, rather than failing the whole package,
        // in a dry run as in an import
        let md_parser = crate::parsers::find_parser("markdown", &all_parsers)?;
        let mut valid = Vec::with_capacity(converted.len());
        let mut card_count = 0usize;
        for note in converted {
            let cards = match note.expected_cards {
                Some(expected) => Ok(expected),
                None => crate::parsers::get_cards(
                    md_parser.as_ref(),
                    None,
                    &note.request.data,
                    false,
                    false,
                )
                .map(|cards| cards.len()),
            };
            match cards {
                Ok(0) => {
                    skipped_notes += 1;
                    warnings.push(format!(
                        "Skipped Anki note {}: it makes no cards",
                        note.anki_note_id
                    ));
                }
                Ok(count) => {
                    card_count += count;
                    valid.push(note);
                }
                Err(e) => {
                    skipped_notes += 1;
                    warnings.push(format!("Skipped Anki note {}: {e}", note.anki_note_id));
                }
            }
        }

        let mut settings_cards: HashMap<i64, usize> = HashMap::new();
        for card in &card_rows {
            *settings_cards.entry(card.home_deck()).or_default() += 1;
        }
        let source = SettingsSource {
            settings: &settings,
            decks: &decks,
            cards: &settings_cards,
            collection: options.collection,
        };

        if options.dry_run {
            // The reviews an import would replay: those of cards it makes
            let mut review_count = 0usize;
            let mut without_reviews = 0usize;
            if options.with_history {
                for note in &valid {
                    for anki_card in cards_by_note.get(&note.anki_note_id).into_iter().flatten() {
                        if note.ord_to_order.contains_key(&anki_card.ord) {
                            match anki_reviews(&anki_pool, anki_card.id, 0).await? {
                                Ok(reviews) => {
                                    review_count += reviews.len();
                                    if reviews.is_empty() && anki_card.r#type == 2 {
                                        without_reviews += 1;
                                    }
                                }
                                Err(e) => warnings.push(format!(
                                    "Skipped reviews for Anki card {}: {e}",
                                    anki_card.id
                                )),
                            }
                        }
                    }
                }
            }
            warnings.extend(without_reviews_warning(without_reviews));
            // The parser an import would add
            let has_markdown: Option<i64> =
                sqlx::query_scalar("SELECT id FROM parser WHERE name = 'markdown'")
                    .fetch_optional(db)
                    .await
                    .map_err(|e| Error::Sqlx { source: e })?;
            let parsers_added = if has_markdown.is_none() && !valid.is_empty() {
                vec!["markdown".to_string()]
            } else {
                Vec::new()
            };
            anki_pool.close().await;
            let report = if options.with_settings {
                preview_settings(db, &source, &mut warnings).await?
            } else {
                SettingsReport::default()
            };
            return Ok(ImportApkgResponse {
                note_count: valid.len(),
                card_count,
                review_count,
                media_count,
                skipped_notes,
                duplicate_notes,
                parsers_added,
                event_ids: Vec::new(),
                note_ids: Vec::new(),
                warnings,
                settings_set: report.set,
                settings_kept: report.kept,
                settings_notes: report.notes,
            });
        }

        if valid.is_empty() {
            anki_pool.close().await;
            // Its notes may have been imported before, without its settings
            let mut event_ids = Vec::new();
            let report = if options.with_settings {
                import_settings(db, &source, &mut event_ids, &mut warnings).await?
            } else {
                SettingsReport::default()
            };
            return Ok(ImportApkgResponse {
                media_count,
                skipped_notes,
                duplicate_notes,
                event_ids,
                warnings,
                settings_set: report.set,
                settings_kept: report.kept,
                settings_notes: report.notes,
                ..ImportApkgResponse::default()
            });
        }

        let mut parsers_added = Vec::new();
        let md_parser_id = parser_id(db, "markdown", &mut parsers_added).await?;
        let requests: Vec<CreateNoteRequest> = valid.iter().map(|c| c.request.clone()).collect();
        let created = create_notes(
            db,
            CreateNotesRequest {
                parser_id: md_parser_id,
                requests,
            },
            at,
            &all_parsers,
            true,
        )
        .await?;

        // Every change the import makes is one undo, led by the notes' creation
        let mut events: Vec<i64> = created.event_id.into_iter().collect();
        let applied = async {
            // Settings first, as the reviews are replayed with them
            let report = if options.with_settings {
                import_settings(db, &source, &mut events, &mut warnings).await?
            } else {
                SettingsReport::default()
            };
            keep_creation_dates(db, &valid, &created.notes, at).await?;
            let counts = apply_cards(
                db,
                &anki_pool,
                &valid,
                &created.notes,
                &cards_by_note,
                &source,
                options,
                at,
                &mut events,
                &mut warnings,
            )
            .await?;
            Ok((counts, report))
        }
        .await;
        anki_pool.close().await;
        let grouped = group_events(db, &events).await;
        match applied.and_then(|counts| grouped.map(|()| counts)) {
            Ok(((card_count, review_count), report)) => Ok(ImportApkgResponse {
                note_count: created.notes.len(),
                card_count,
                review_count,
                media_count,
                skipped_notes,
                duplicate_notes,
                parsers_added,
                event_ids: events.first().copied().into_iter().collect(),
                note_ids: created.notes.iter().map(|note| note.id).collect(),
                warnings,
                settings_set: report.set,
                settings_kept: report.kept,
                settings_notes: report.notes,
            }),
            // All or nothing: what it imported is undone
            Err(error) => {
                if let Some(&leader) = events.first() {
                    // Grouped now if the grouping failed, so the undo takes it all
                    let _ = group_events(db, &events).await;
                    if let Err(undo_error) = undo_event(
                        db,
                        UndoEventRequest {
                            event_id: Some(leader),
                            undo_group: true,
                        },
                    )
                    .await
                    {
                        return Err(adapter_error(format!(
                            "Importing the package failed ({error}), and so did removing what it \
                             had imported ({undo_error}): undo event {leader} to remove it"
                        )));
                    }
                }
                Err(error)
            }
        }
    }

    /// Anki's settings, with what tells where they go (see [`apkg_settings::carry_over`])
    struct SettingsSource<'a> {
        settings: &'a AnkiSettings,
        decks: &'a HashMap<i64, DeckNode>,
        cards: &'a HashMap<i64, usize>,
        collection: bool,
    }

    impl SettingsSource<'_> {
        fn carry_over(&self, doc: &mut toml_edit::DocumentMut) -> Result<SettingsReport, Error> {
            let Self {
                settings,
                decks,
                cards,
                collection,
            } = self;
            apkg_settings::carry_over(doc, settings, decks, cards, *collection)
        }

        /// The desired retention Anki schedules the cards of deck `id` with
        fn desired_retention(&self, id: i64) -> Option<f64> {
            let deck = self.decks.get(&id)?;
            deck.desired_retention.or_else(|| {
                self.settings
                    .options
                    .get(&deck.options_id)?
                    .desired_retention
            })
        }
    }

    /// What [`import_settings`] would do. Settings that wouldn't be valid are left out, with a
    /// warning, rather than failing the import.
    async fn preview_settings(
        db: &SqlitePool,
        source: &SettingsSource<'_>,
        warnings: &mut Vec<String>,
    ) -> Result<SettingsReport, Error> {
        crate::settings::load(db).await?;
        let text = crate::settings::cached();
        let mut doc = crate::settings::parse_document(
            text.as_deref().unwrap_or_default(),
            "the collection's settings",
        )?;
        let report = source.carry_over(&mut doc)?;
        if !report.set.is_empty()
            && let Err(e) = crate::settings::validate_edit(
                text.as_deref().unwrap_or_default(),
                &doc.to_string(),
            )
        {
            warnings.push(format!("Anki's settings aren't carried over: {e}"));
            return Ok(SettingsReport::default());
        }
        Ok(report)
    }

    /// Carries Anki's settings over to the collection's, as one change logged in `events`
    async fn import_settings(
        db: &SqlitePool,
        source: &SettingsSource<'_>,
        events: &mut Vec<i64>,
        warnings: &mut Vec<String>,
    ) -> Result<SettingsReport, Error> {
        let report = preview_settings(db, source, warnings).await?;
        if !report.set.is_empty() {
            let change = crate::settings::edit(db, true, |doc| {
                source.carry_over(doc)?;
                Ok(())
            })
            .await?;
            events.extend(change.event_id);
        }
        Ok(report)
    }

    /// Gives notes and their cards the time Anki's were created, which an Anki note's id is, so
    /// they are learned in that order
    async fn keep_creation_dates(
        db: &SqlitePool,
        notes: &[ConvertedNote],
        created: &[crate::schema::note::NoteResponse],
        at: DateTime<Utc>,
    ) -> Result<(), Error> {
        // Before 2001, an id is no time: some tools number notes from 1
        const EARLIEST_MS: i64 = 1_000_000_000_000;
        let mut tx = db.begin().await.map_err(|e| Error::Sqlx { source: e })?;
        for (note, created) in notes.iter().zip(created) {
            if !(EARLIEST_MS..at.timestamp_millis()).contains(&note.anki_note_id) {
                continue;
            }
            for sql in [
                "UPDATE note SET created_at = ? WHERE id = ?",
                "UPDATE card SET created_at = ? WHERE note_id = ?",
            ] {
                sqlx::query(sql)
                    .bind(note.anki_note_id / 1000)
                    .bind(created.id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| Error::Sqlx { source: e })?;
            }
        }
        tx.commit().await.map_err(|e| Error::Sqlx { source: e })
    }

    /// `due` moved by whole days to the day `day` of an Anki collection begun at `crt`, so it keeps
    /// its time of day
    fn moved_to_anki_day(
        due: DateTime<Utc>,
        day: i64,
        crt: i64,
        zone: crate::api::statistics::local_time::Zone,
    ) -> Option<DateTime<Utc>> {
        // The middle of the day, as Anki's days start at another hour after a clock change
        let seconds = day.checked_mul(86_400)?.checked_add(crt + 43_200)?;
        let target = study_date(DateTime::from_timestamp(seconds, 0)?, zone);
        let days = (target - study_date(due, zone)).num_days();
        let moved = due.checked_add_signed(chrono::Duration::days(days))?;
        if study_date(moved, zone) == target {
            Some(moved)
        } else {
            // A clock change on the way moved it past the day's start
            zone.start_of(target)
                .checked_add_signed(chrono::Duration::hours(12))
        }
    }

    /// The reviews of the Anki card `anki_card_id` to replay on the card `card_id`, or why they
    /// can't be
    async fn anki_reviews(
        anki_pool: &SqlitePool,
        anki_card_id: i64,
        card_id: i64,
    ) -> Result<Result<Vec<(RatingSubmission, DateTime<Utc>)>, String>, Error> {
        let revlog_rows: Vec<DbRevLogRow> =
            // Without those of a filtered deck that doesn't reschedule (type 3 with no ease
            // factor), which Anki doesn't schedule by either
            sqlx::query_as(
                "SELECT * FROM revlog WHERE cid = ? AND NOT (type = 3 AND factor = 0) \
                 ORDER BY id ASC",
            )
            .bind(anki_card_id)
            .fetch_all(anki_pool)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
        Ok(parse_anki_revlog_rows(&revlog_rows, card_id))
    }

    fn without_reviews_warning(cards: usize) -> Option<String> {
        (cards > 0).then(|| {
            format!(
                "{cards} card(s) have a due date in Anki but no reviews, as when it was set by \
                 hand, so they are new"
            )
        })
    }

    /// Puts `events` in the group of the first, so undoing it undoes them all, with the groups
    /// they lead
    async fn group_events(db: &SqlitePool, events: &[i64]) -> Result<(), Error> {
        let Some((&leader, others)) = events.split_first() else {
            return Ok(());
        };
        for chunk in others.chunks(400) {
            let placeholders = vec!["?"; chunk.len()].join(", ");
            let sql = format!(
                "UPDATE event SET group_id = ? WHERE id = ? OR id IN ({placeholders}) \
                 OR group_id IN ({placeholders})"
            );
            let mut query = sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(leader)
                .bind(leader);
            for id in chunk {
                query = query.bind(id);
            }
            for id in chunk {
                query = query.bind(id);
            }
            query
                .execute(db)
                .await
                .map_err(|e| Error::Sqlx { source: e })?;
        }
        Ok(())
    }

    /// Replays the reviews of each of `notes`' Anki cards on the card it became, and sets their
    /// flags, states and desired retention. Returns how many cards and reviews there were, and
    /// adds the events it made to `events`.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "the import's state, passed down once"
    )]
    async fn apply_cards(
        db: &SqlitePool,
        anki_pool: &SqlitePool,
        notes: &[ConvertedNote],
        created: &[crate::schema::note::NoteResponse],
        cards_by_note: &HashMap<i64, Vec<&ApkgCardRow>>,
        source: &SettingsSource<'_>,
        options: &ImportApkgOptions,
        at: DateTime<Utc>,
        events: &mut Vec<i64>,
        warnings: &mut Vec<String>,
    ) -> Result<(usize, usize), Error> {
        let zone = crate::config::read_external_config()?.zone();
        let crt: i64 = sqlx::query_scalar("SELECT crt FROM col")
            .fetch_one(anki_pool)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
        let mut card_count = 0usize;
        let mut review_count = 0usize;
        // Cards Anki has in review without a review to replay
        let mut without_reviews = 0usize;
        for (conv, created_note) in notes.iter().zip(created) {
            let spares_cards: Vec<Card> =
                sqlx::query_as(r#"SELECT * FROM card WHERE note_id = ? ORDER BY "order" ASC"#)
                    .bind(created_note.id)
                    .fetch_all(db)
                    .await
                    .map_err(|e| Error::Sqlx { source: e })?;
            card_count += spares_cards.len();

            let by_order: BTreeMap<u32, &Card> =
                spares_cards.iter().map(|c| (c.order, c)).collect();
            let anki_cards = cards_by_note
                .get(&conv.anki_note_id)
                .map_or(&[][..], Vec::as_slice);
            // A card of a cloze merged into another has none of its own
            let pairs: Vec<(&ApkgCardRow, &Card)> = anki_cards
                .iter()
                .filter_map(|anki_card| {
                    let order = conv.ord_to_order.get(&anki_card.ord)?;
                    Some((*anki_card, by_order.get(order).copied()?))
                })
                .collect();

            // The reviews of all of the note's cards first, since one's can bury another
            let mut replayed: HashSet<i64> = HashSet::new();
            if options.with_history {
                for (anki_card, card) in &pairs {
                    #[cfg(test)]
                    fail_point::reached(review_count)?;
                    let reviews = match anki_reviews(anki_pool, anki_card.id, card.id).await? {
                        Ok(reviews) => reviews,
                        Err(e) => {
                            warnings.push(format!(
                                "Skipped reviews for Anki card {}: {e}",
                                anki_card.id
                            ));
                            continue;
                        }
                    };
                    let last = reviews.last().map(|(_, reviewed_at)| *reviewed_at);
                    for (rating_submission, reviewed_at) in reviews {
                        let response = submit_study_action(
                            db,
                            SubmitStudyActionRequest {
                                scheduler_name: "fsrs".to_string(),
                                action: StudyAction::Rate(rating_submission),
                                action_id: Some(crate::api::review::new_action_id()),
                            },
                            reviewed_at,
                        )
                        .await?;
                        events.extend(response.event_id);
                        review_count += 1;
                    }
                    match last {
                        // Reset in Anki since
                        Some(last) if anki_card.r#type == 0 => {
                            let forgotten_at = last + chrono::Duration::seconds(1);
                            let response = forget_card(db, card.id, forgotten_at, true).await?;
                            events.extend(response.event_id);
                        }
                        Some(_) => {
                            replayed.insert(card.id);
                        }
                        None if anki_card.r#type == 2 => without_reviews += 1,
                        None => {}
                    }
                }
            }

            for (anki_card, card) in pairs {
                let card: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
                    .bind(card.id)
                    .fetch_one(db)
                    .await
                    .map_err(|e| Error::Sqlx { source: e })?;
                // Anki writes the desired retention it scheduled a card with into it, which comes
                // with its reviews. Other cards have their deck's.
                let card_data: Value = serde_json::from_str(&anki_card.data).unwrap_or(Value::Null);
                let desired_retention = card_data
                    .get("dr")
                    .and_then(Value::as_f64)
                    .filter(|_| options.with_history)
                    .and_then(apkg_settings::valid_retention)
                    .or_else(|| {
                        let deck = options.with_settings.then(|| anki_card.home_deck())?;
                        source.desired_retention(deck)
                    })
                    .filter(|dr| (dr - DEFAULT_DESIRED_RETENTION).abs() > 1e-9);
                // Its flag, and whether it's suspended or buried, are the card's own, kept with
                // or without its reviews
                let special_state = match anki_card.queue {
                    -1 => Some(Some(SpecialStateUpdate::Suspended)),
                    // Buried with its siblings (-2) or by hand (-3)
                    -2 | -3 => Some(Some(SpecialStateUpdate::Buried)),
                    // Replaying its reviews made it a leech, or buried it with a sibling
                    _ if card.special_state.is_some() => Some(None),
                    _ => None,
                };
                let flag = u8::try_from(anki_card.flags & 7)
                    .ok()
                    .and_then(crate::model::CardFlag::from_u8)
                    .filter(|f| *f != crate::model::CardFlag::None);
                if desired_retention.is_some() || special_state.is_some() || flag.is_some() {
                    let response = update_cards(
                        db,
                        UpdateCardsRequest {
                            selector: CardsSelector::Ids(vec![card.id]),
                            desired_retention,
                            special_state,
                            due: None,
                            flag,
                            tags: UpdateTags::None,
                        },
                        at,
                        false,
                    )
                    .await?;
                    events.extend(response.event_id);
                }
                // Due the day it is in Anki, whatever replaying its reviews made of it. After its
                // desired retention, which moves it.
                if let Some(day) = anki_card.review_day()
                    && replayed.contains(&card.id)
                {
                    let (state, due): (crate::model::StateId, i64) =
                        sqlx::query_as("SELECT state, due FROM card WHERE id = ?")
                            .bind(card.id)
                            .fetch_one(db)
                            .await
                            .map_err(|e| Error::Sqlx { source: e })?;
                    let due = DateTime::from_timestamp(due, 0).unwrap_or(at);
                    if state != NEW_CARD_STATE
                        && let Some(moved) = moved_to_anki_day(due, day, crt, zone)
                        && moved != due
                    {
                        // Logged, so that an undo takes back its row in the review log
                        let response = update_cards(
                            db,
                            UpdateCardsRequest {
                                selector: CardsSelector::Ids(vec![card.id]),
                                desired_retention: None,
                                special_state: None,
                                due: Some(moved),
                                flag: None,
                                tags: UpdateTags::None,
                            },
                            at,
                            true,
                        )
                        .await?;
                        events.extend(response.event_id);
                    }
                }
            }
        }
        warnings.extend(without_reviews_warning(without_reviews));
        Ok((card_count, review_count))
    }

    /// A failure partway through an import, for the tests of what it leaves
    #[cfg(test)]
    pub(in crate::adapters::impls::anki) mod fail_point {
        use std::cell::Cell;

        thread_local! {
            static AFTER_REVIEWS: Cell<Option<usize>> = const { Cell::new(None) };
        }

        /// Makes imports on this thread fail once they have replayed `reviews` reviews
        pub(in crate::adapters::impls::anki) fn fail_after_reviews(reviews: Option<usize>) {
            AFTER_REVIEWS.with(|cell| cell.set(reviews));
        }

        pub(super) fn reached(reviews: usize) -> Result<(), crate::Error> {
            if AFTER_REVIEWS
                .with(Cell::get)
                .is_some_and(|after| reviews >= after)
            {
                return Err(super::adapter_error("the test's failure"));
            }
            Ok(())
        }
    }

    #[cfg(test)]
    mod tests {
        use std::io::Write as _;

        use super::*;
        use crate::api::note::export_cards::CardExportFormat;
        use crate::api::note::export_cards::ExportCardsRequest;
        use crate::api::note::export_cards::export_cards;

        #[test]
        fn entries_past_their_limit_are_refused_without_reading_them_all() {
            // 1 MiB of zeros, which deflates to a few KiB: a small zip that would be large
            let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zip.start_file("collection.anki21", options).unwrap();
            zip.write_all(&vec![0u8; 1024 * 1024]).unwrap();
            let bytes = zip.finish().unwrap().into_inner();
            assert!(bytes.len() < 64 * 1024, "{}", bytes.len());
            let mut archive = ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();
            let error = read_zip_entry(&mut archive, "collection.anki21", 1024 * 512)
                .unwrap_err()
                .to_string();
            assert!(error.contains("limit"), "{error}");
            assert_eq!(
                read_zip_entry(&mut archive, "collection.anki21", 1024 * 1024)
                    .unwrap()
                    .len(),
                1024 * 1024
            );
            let error = read_zip_entry(&mut archive, "missing", 10)
                .unwrap_err()
                .to_string();
            assert!(error.contains("missing"), "{error}");
        }

        #[test]
        fn review_logs_become_ratings() {
            let row = |id: i64, ease: i64, kind: i64| DbRevLogRow {
                id,
                ease,
                r#type: kind,
                ivl: 1,
                time: 4_500,
            };
            let reviews = parse_anki_revlog_rows(
                &[
                    row(1_700_000_000_000, 1, 0),
                    row(1_700_000_060_000, 3, 0),
                    // A set due date, a manual reschedule (`type = 4`, `ease = 0`)
                    row(1_700_086_400_000, 0, 4),
                    row(1_700_172_800_000, 4, 1),
                    row(1_700_259_200_000, 2, 3),
                ],
                7,
            )
            .unwrap();
            let ratings: Vec<u32> = reviews.iter().map(|(r, _)| r.rating).collect();
            assert_eq!(ratings, [1, 3, 4, 2]);
            assert!(reviews.iter().all(|(r, _)| r.card_id == 7));
            assert_eq!(
                reviews[0].0.recall_duration,
                chrono::Duration::milliseconds(4_500)
            );
            assert_eq!(reviews[0].1.timestamp_millis(), 1_700_000_000_000);
            // An ease Anki doesn't write: the card's reviews are left out, with a warning
            assert!(parse_anki_revlog_rows(&[row(1_700_000_000_000, 5, 1)], 7).is_err());
        }

        #[test]
        fn media_names_decode_and_hash() {
            assert_eq!(
                percent_decode("a%20b%C3%BC.png").as_deref(),
                Some("a bü.png")
            );
            assert_eq!(percent_decode("plain.png"), None);
            assert_eq!(percent_decode("100%.png").as_deref(), Some("100%.png"));
            let hashed = hashed_media_name("My Diagram ü.PNG", b"x").unwrap();
            assert!(hashed.starts_with("my-diagram-"), "{hashed}");
            assert_eq!(
                Path::new(&hashed).extension(),
                Some("png".as_ref()),
                "{hashed}"
            );
            // Path separators are no way out of the media directory
            let hashed = hashed_media_name("../../etc/passwd.png", b"x").unwrap();
            assert!(!hashed.contains('/') && !hashed.contains(".."), "{hashed}");
            assert_eq!(hashed_media_name("no extension", b"x"), None);
            assert!(
                hashed_media_name("ü.png", b"x")
                    .unwrap()
                    .starts_with("media-")
            );
        }

        #[test]
        fn note_type_kinds_come_from_their_config_not_bytes_that_look_like_it() {
            // A `Notetype.Config` of a normal note type: `css` (3), then `reqs` (8), whose
            // `CardRequirement { card_ord = 1 }` is the bytes `08 01` of a cloze type's `kind`
            let mut normal = vec![0x1A, 0x03, b'c', b's', b's'];
            normal.extend([0x42, 0x02, 0x08, 0x01]);
            assert_eq!(proto_varint(&normal, 1), 0);
            let cloze = [0x08, 0x01, 0x1A, 0x00];
            assert_eq!(proto_varint(&cloze, 1), 1);
            // `original_stock_kind` (9)
            assert_eq!(proto_varint(&[0x48, 0x06], 9), STOCK_KIND_IMAGE_OCCLUSION);
            // Cut short: the fields before are kept
            assert_eq!(proto_fields(&[0x08, 0x01, 0x12, 0x05, b'a']).len(), 1);
            assert_eq!(proto_fields(&[0xFF]).len(), 0);

            let names = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
            let basic = AnkiModel::new(
                "Basic",
                false,
                1,
                &names(&["Front", "Back"]),
                &names(&["{{Front}}"]),
            );
            assert_eq!(
                (basic.kind, basic.reverse),
                (ModelKind::Normal, Reverse::No)
            );
            let reversed = AnkiModel::new(
                "Basic (and reversed card)",
                false,
                2,
                &names(&["Front", "Back"]),
                &names(&["{{Front}}", "{{Back}}"]),
            );
            assert_eq!(reversed.reverse, Reverse::Always);
            let optional = AnkiModel::new(
                "Basic (optional reversed card)",
                false,
                3,
                &names(&["Front", "Back", "Add Reverse"]),
                &names(&["{{Front}}", "{{#Add Reverse}}{{Back}}{{/Add Reverse}}"]),
            );
            assert_eq!(optional.reverse, Reverse::IfField(2));
            // Both cards conditional on the same field: no field decides the reverse alone
            let both = AnkiModel::new(
                "Both",
                false,
                0,
                &names(&["Front", "Back", "Show"]),
                &names(&["{{#Show}}{{Front}}{{/Show}}", "{{#Show}}{{Back}}{{/Show}}"]),
            );
            assert_eq!(both.reverse, Reverse::Always);
            let typed = AnkiModel::new(
                "Basic (type in the answer)",
                false,
                4,
                &names(&["Front", "Back"]),
                &names(&["{{Front}}\n\n{{type:Back}}"]),
            );
            assert!(typed.is_typed);
            let cloze = AnkiModel::new(
                "My cloze",
                false,
                0,
                &names(&["Text"]),
                &names(&["{{cloze:Text}}"]),
            );
            assert_eq!((cloze.kind, cloze.reverse), (ModelKind::Cloze, Reverse::No));
            let occlusion = AnkiModel::new(
                "Image Occlusion",
                true,
                STOCK_KIND_IMAGE_OCCLUSION,
                &names(&["Occlusion", "Image", "Header", "Back Extra", "Comments"]),
                &names(&["<div>{{cloze:Occlusion}}</div>"]),
            );
            assert_eq!(occlusion.kind, ModelKind::ImageOcclusion);
            // A renamed copy, whose stock kind Anki may not have kept
            let renamed = AnkiModel::new(
                "My occlusions",
                true,
                0,
                &names(&["Occlusion", "Image"]),
                &names(&["<div>{{cloze:Occlusion}}</div>"]),
            );
            assert_eq!(renamed.kind, ModelKind::ImageOcclusion);
        }

        #[test]
        fn parse_media_protobuf_decodes_entries() {
            // MediaEntries { entries: [MediaEntry { name: "a.png" }, MediaEntry { name: "b.mp3" }] }
            let mut buf = Vec::new();
            for name in ["a.png", "b.mp3"] {
                let mut entry = vec![0x0A, u8::try_from(name.len()).unwrap()];
                entry.extend_from_slice(name.as_bytes());
                buf.push(0x0A);
                buf.push(u8::try_from(entry.len()).unwrap());
                buf.extend_from_slice(&entry);
            }
            let map = parse_media_protobuf(&buf);
            assert_eq!(map.get("0").map(String::as_str), Some("a.png"));
            assert_eq!(map.get("1").map(String::as_str), Some("b.mp3"));
        }

        #[sqlx::test]
        async fn apkg_round_trip_imports_clozes_and_history(pool: SqlitePool) {
            let parser = crate::api::parser::tests::create_parser_helper(&pool, "markdown").await;
            let created = create_notes(
                &pool,
                CreateNotesRequest {
                    parser_id: parser.id,
                    requests: vec![CreateNoteRequest {
                        data: "Euler: {{Paris}} is in France and {{Berlin}} in Germany."
                            .to_string(),
                        keywords: vec![],
                        tags: vec!["geo:europe".to_string()],
                        is_suspended: false,
                        custom_data: Map::new(),
                    }],
                },
                Utc::now(),
                &get_all_parsers(),
                false,
            )
            .await
            .unwrap();
            let card_id: i64 = sqlx::query_scalar(
                r#"SELECT id FROM card WHERE note_id = ? ORDER BY "order" LIMIT 1"#,
            )
            .bind(created.notes[0].id)
            .fetch_one(&pool)
            .await
            .unwrap();
            submit_study_action(
                &pool,
                SubmitStudyActionRequest {
                    scheduler_name: "fsrs".to_string(),
                    action: StudyAction::Rate(crate::schema::review::RatingSubmission {
                        card_id,
                        rating: 3,
                        recall_duration: chrono::Duration::seconds(4),
                        rate_duration: chrono::Duration::seconds(1),
                        tag_id: None,
                    }),
                    action_id: Some(crate::api::review::new_action_id()),
                },
                Utc::now(),
            )
            .await
            .unwrap();

            let exported = export_cards(
                &pool,
                ExportCardsRequest {
                    query: "tag=\"geo:europe\"".to_string(),
                    format: CardExportFormat::Apkg,
                    with_history: true,
                },
                Utc::now(),
            )
            .await
            .unwrap();
            let apkg_bytes = exported.bytes().unwrap();

            // Import into a fresh database
            let fresh = SqlitePool::connect("sqlite::memory:").await.unwrap();
            crate::collection::migrate(&fresh).await.unwrap();
            let imported = import_apkg(
                &fresh,
                &apkg_bytes,
                &ImportApkgOptions {
                    with_history: true,
                    tag: Some("from-anki".to_string()),
                    ..ImportApkgOptions::default()
                },
                Utc::now(),
            )
            .await
            .unwrap();
            assert_eq!(imported.note_count, 2);
            assert_eq!(imported.card_count, 2);
            assert_eq!(imported.review_count, 1);
            assert_eq!(imported.parsers_added, ["markdown"]);
            let tags: Vec<String> = sqlx::query_scalar("SELECT name FROM tag ORDER BY name")
                .fetch_all(&fresh)
                .await
                .unwrap();
            assert!(tags.contains(&"geo:europe".to_string()), "{tags:?}");
            assert!(tags.contains(&"from-anki".to_string()), "{tags:?}");
        }

        #[sqlx::test]
        async fn apkg_imports_basic_reversed_cloze_and_media(pool: SqlitePool) {
            let tmp = tempfile::tempdir().unwrap();
            let anki_path = tmp.path().join("collection.anki2");
            let anki = SqlitePool::connect(&format!("sqlite://{}?mode=rwc", anki_path.display()))
                .await
                .unwrap();
            for stmt in [
                "CREATE TABLE col (id integer primary key, crt integer, mod integer, scm integer, ver integer, dty integer, usn integer, ls integer, conf text, models text, decks text, dconf text, tags text)",
                "CREATE TABLE notes (id integer primary key, guid text, mid integer, mod integer, usn integer, tags text, flds text, sfld integer, csum integer, flags integer, data text)",
                "CREATE TABLE cards (id integer primary key, nid integer, did integer, ord integer, mod integer, usn integer, type integer, queue integer, due integer, ivl integer, factor integer, reps integer, lapses integer, left integer, odue integer, odid integer, flags integer, data text)",
                "CREATE TABLE revlog (id integer primary key, cid integer, usn integer, ease integer, ivl integer, lastIvl integer, factor integer, time integer, type integer)",
            ] {
                sqlx::query(stmt).execute(&anki).await.unwrap();
            }
            let models = serde_json::json!({
                "100": {
                    "id": 100, "name": "Basic", "type": 0,
                    "flds": [{"name": "Front"}, {"name": "Back"}],
                    "tmpls": [{"name": "Card 1", "qfmt": "{{Front}}", "afmt": "{{Back}}"}]
                },
                "200": {
                    "id": 200, "name": "Basic (and reversed card)", "type": 0,
                    "flds": [{"name": "Front"}, {"name": "Back"}],
                    "tmpls": [
                        {"name": "Card 1", "qfmt": "{{Front}}", "afmt": "{{Back}}"},
                        {"name": "Card 2", "qfmt": "{{Back}}", "afmt": "{{Front}}"}
                    ]
                },
                "300": {
                    "id": 300, "name": "Cloze", "type": 1,
                    "flds": [{"name": "Text"}, {"name": "Extra"}],
                    "tmpls": [{"name": "Cloze", "qfmt": "{{cloze:Text}}", "afmt": "{{cloze:Text}}<br>{{Extra}}"}]
                }
            });
            let decks = serde_json::json!({
                "1": {"id": 1, "name": "Default"},
                "10": {"id": 10, "name": "Science::Biology"}
            });
            sqlx::query("INSERT INTO col VALUES (1, 0, 0, 0, 11, 0, 0, 0, '{}', ?, ?, '{}', '{}')")
                .bind(models.to_string())
                .bind(decks.to_string())
                .execute(&anki)
                .await
                .unwrap();
            // Note 1: Basic with image
            sqlx::query("INSERT INTO notes VALUES (1, 'g1', 100, 0, 0, ' vocab ', ?, 0, 0, 0, '')")
                .bind("Cell <img src=\"cell.png\">\u{1f}Mitochondria")
                .execute(&anki)
                .await
                .unwrap();
            sqlx::query("INSERT INTO cards VALUES (11, 1, 10, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, '{}')")
                .execute(&anki)
                .await
                .unwrap();
            // Note 2: Reversed
            sqlx::query("INSERT INTO notes VALUES (2, 'g2', 200, 0, 0, '', ?, 0, 0, 0, '')")
                .bind("bonjour\u{1f}hello")
                .execute(&anki)
                .await
                .unwrap();
            sqlx::query("INSERT INTO cards VALUES (21, 2, 10, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, '{}')")
                .execute(&anki)
                .await
                .unwrap();
            sqlx::query("INSERT INTO cards VALUES (22, 2, 10, 1, 0, 0, 0, -1, 1, 0, 0, 0, 0, 0, 0, 0, 0, '{}')")
                .execute(&anki)
                .await
                .unwrap();
            // Note 3: Cloze with hint and MathJax
            sqlx::query("INSERT INTO notes VALUES (3, 'g3', 300, 0, 0, 'math::calc', ?, 0, 0, 0, '')")
                .bind("Derivative of \\(x^2\\) is {{c1::\\(2x\\)::power rule}} and {{c2::linear}}\u{1f}Extra note")
                .execute(&anki)
                .await
                .unwrap();
            sqlx::query("INSERT INTO cards VALUES (31, 3, 10, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, '{}')")
                .execute(&anki)
                .await
                .unwrap();
            sqlx::query("INSERT INTO cards VALUES (32, 3, 10, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, '{}')")
                .execute(&anki)
                .await
                .unwrap();
            anki.close().await;

            // Build `.apkg` with a tiny valid 1x1 PNG
            let png_bytes: &[u8] = &[
                0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
                0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
                0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
                0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
                0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
            ];
            let db_bytes = std::fs::read(&anki_path).unwrap();
            let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("collection.anki21", opts).unwrap();
            zip.write_all(&db_bytes).unwrap();
            zip.start_file("media", opts).unwrap();
            zip.write_all(br#"{"0":"cell.png"}"#).unwrap();
            zip.start_file("0", opts).unwrap();
            zip.write_all(png_bytes).unwrap();
            let apkg = zip.finish().unwrap().into_inner();

            let res = import_apkg(&pool, &apkg, &ImportApkgOptions::default(), Utc::now())
                .await
                .unwrap();
            assert_eq!(res.note_count, 3);
            assert_eq!(res.card_count, 5); // 1 basic + 2 reversed + 2 cloze
            assert_eq!(res.media_count, 1);
            assert!(res.warnings.is_empty(), "{:?}", res.warnings);

            let notes: Vec<String> = sqlx::query_scalar("SELECT data FROM note ORDER BY id")
                .fetch_all(&pool)
                .await
                .unwrap();
            assert!(notes[0].contains("cell-"), "{}", notes[0]);
            assert!(notes[0].contains(".png)"), "{}", notes[0]);
            assert!(notes[1].contains("{{[o:1] bonjour }}"), "{}", notes[1]);
            assert!(notes[1].contains("{{[o:2] hello }}"), "{}", notes[1]);
            assert!(
                notes[2].contains("Derivative of $x^2$ is {{[h:power rule;o:1] $2x$ }}"),
                "{}",
                notes[2]
            );
            assert!(notes[2].contains("Extra note"), "{}", notes[2]);

            // Card 2 of reversed note was suspended in Anki (`queue = -1`)
            let suspended: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM card WHERE special_state = 1")
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(suspended, 1);

            let tags: Vec<String> = sqlx::query_scalar("SELECT name FROM tag ORDER BY name")
                .fetch_all(&pool)
                .await
                .unwrap();
            assert!(tags.contains(&"Science:Biology".to_string()), "{tags:?}");
            assert!(tags.contains(&"math:calc".to_string()), "{tags:?}");
        }
    }
}

#[cfg(not(target_family = "wasm"))]
pub(in crate::adapters::impls::anki) use native::ProtoValue;
#[cfg(not(target_family = "wasm"))]
pub(in crate::adapters::impls::anki) use native::adapter_error;
#[cfg(all(test, not(target_family = "wasm")))]
pub(in crate::adapters::impls::anki) use native::fail_point;
#[cfg(not(target_family = "wasm"))]
pub(in crate::adapters::impls::anki) use native::has_table;
#[cfg(not(target_family = "wasm"))]
pub use native::import_apkg;
#[cfg(not(target_family = "wasm"))]
pub(in crate::adapters::impls::anki) use native::normalize_tag;
#[cfg(not(target_family = "wasm"))]
pub(in crate::adapters::impls::anki) use native::proto_fields;
