//! Direct import of Anki packages (`.apkg`), without a running Anki or `AnkiConnect`.
//!
//! Supports:
//! - Anki 2.0 (`collection.anki2`, including spares' own `--format apkg` exports), Anki 2.1
//!   (`collection.anki21`), and Anki 23.10+ (`collection.anki21b` when `zstd` is on `PATH`).
//! - **Cloze** note types (`{{c1::answer}}` and `{{c1::answer::hint}}`), **Basic**, **Basic
//!   (and reversed card)**, **Basic (optional reversed card)**, **Basic (type in the answer)**,
//!   and custom multi-field note types.
//! - Embedded images (`<img src="...">`) and audio (`[sound:...]`), stored in the collection's
//!   media directory under spares' content-hashed names so they sync across devices.
//! - Deck hierarchy mapped to hierarchical tags (`Parent::Child` -> `Parent:Child`), Anki tags
//!   (`a::b` -> `a:b`), and optional review history / scheduling replay (`with_history`).

use serde::Deserialize;
use serde::Serialize;

fn default_true() -> bool {
    true
}

/// Options for importing an Anki `.apkg` archive.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ImportApkgOptions {
    /// Replay each card's Anki review history and keep its suspended/buried state and desired
    /// retention. When `false`, every imported card starts as new.
    #[serde(default = "default_true")]
    pub with_history: bool,
    /// Optional tag added to every imported note (e.g. `"imported:anki"`).
    #[serde(default)]
    pub tag: Option<String>,
    /// Parse the package and return counts without writing notes, media, or reviews.
    #[serde(default)]
    pub dry_run: bool,
}

impl Default for ImportApkgOptions {
    fn default() -> Self {
        Self {
            with_history: true,
            tag: None,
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
    pub parsers_added: Vec<String>,
    pub event_ids: Vec<i64>,
    pub warnings: Vec<String>,
}

#[cfg(not(target_family = "wasm"))]
mod native {
    use std::collections::BTreeMap;
    use std::collections::HashMap;
    use std::collections::HashSet;
    use std::io::Cursor;
    use std::io::Read;
    use std::io::Write;
    use std::path::Path;
    use std::process::Command;
    use std::process::Stdio;

    use chrono::DateTime;
    use chrono::Utc;
    use serde_json::Map;
    use serde_json::Value;
    use sqlx::FromRow;
    use sqlx::SqlitePool;
    use zip::ZipArchive;

    use super::ImportApkgOptions;
    use super::ImportApkgResponse;
    use crate::AdapterErrorKind;
    use crate::Error;
    use crate::LibraryError;
    use crate::adapters::impls::anki::ANKI_ADAPTER_NAME;
    use crate::adapters::impls::anki::database::parse_anki_revlog_rows;
    use crate::adapters::impls::anki::types::DbRevLogRow;
    use crate::adapters::impls::anki::utils::take_anki_tts;
    use crate::api::card::update_cards;
    use crate::api::note::create_notes;
    use crate::api::note::share_bundle::parser_id;
    use crate::api::review::submit_study_action;
    use crate::helpers::get_or_compile_regex;
    use crate::model::Card;
    use crate::model::DEFAULT_DESIRED_RETENTION;
    use crate::model::NOTE_ID_KEY;
    use crate::parsers::get_all_parsers;
    use crate::parsers::tts::TtsSetting;
    use crate::schema::card::CardsSelector;
    use crate::schema::card::SpecialStateUpdate;
    use crate::schema::card::UpdateCardsRequest;
    use crate::schema::note::CreateNoteRequest;
    use crate::schema::note::CreateNotesRequest;
    use crate::schema::note::UpdateTags;
    use crate::schema::review::StudyAction;
    use crate::schema::review::SubmitStudyActionRequest;
    use crate::sync::media::MediaKind;
    use crate::sync::media::store_media;

    /// Maximum decompressed SQLite size read from an `.apkg` archive (256 MiB).
    const MAX_APKG_DB_SIZE: u64 = 256 * 1024 * 1024;
    /// Maximum single media file size extracted from an `.apkg` archive (64 MiB).
    const MAX_APKG_MEDIA_FILE_SIZE: u64 = 64 * 1024 * 1024;
    /// Maximum total extracted media bytes per `.apkg` archive (512 MiB).
    const MAX_APKG_TOTAL_MEDIA_SIZE: u64 = 512 * 1024 * 1024;
    const HASH_PREFIX_LEN: usize = 12;

    fn adapter_error(msg: impl Into<String>) -> Error {
        Error::Library(LibraryError::Adapter(AdapterErrorKind::Custom {
            adapter_name: ANKI_ADAPTER_NAME.to_string(),
            error: msg.into(),
        }))
    }

    #[derive(Clone, Debug)]
    struct AnkiModel {
        is_cloze: bool,
        is_typed: bool,
        is_reversed: bool,
        optional_reverse_field: Option<usize>,
    }

    #[derive(Debug, FromRow)]
    struct ApkgNoteRow {
        id: i64,
        mid: i64,
        flds: String,
        tags: String,
    }

    #[derive(Debug, FromRow)]
    struct ApkgCardRow {
        id: i64,
        nid: i64,
        did: i64,
        ord: i64,
        queue: i64,
        flags: i64,
        data: String,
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
                Err(zstd_err) => {
                    if has_entry(&mut zip, "collection.anki21") {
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
                        return Err(adapter_error(format!(
                            "This .apkg uses Anki's zstd-compressed format (collection.anki21b), \
                             which needs `zstd` installed on PATH ({zstd_err}). Install `zstd`, \
                             or re-export from Anki with \"Support older Anki versions\" enabled."
                        )));
                    }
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
        let mut child = Command::new("zstd")
            .args(["-d", "-q", "-c"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| adapter_error(format!("Failed to run `zstd`: {e}")))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(input)
                .map_err(|e| adapter_error(format!("Failed writing to `zstd`: {e}")))?;
        }
        let mut out = Vec::new();
        if let Some(stdout) = child.stdout.take() {
            stdout
                .take(limit + 1)
                .read_to_end(&mut out)
                .map_err(|e| adapter_error(format!("Failed reading `zstd` output: {e}")))?;
        }
        let status = child
            .wait()
            .map_err(|e| adapter_error(format!("Failed waiting for `zstd`: {e}")))?;
        if !status.success() {
            return Err(adapter_error(format!("`zstd -d` exited with {status}")));
        }
        if out.len() as u64 > limit {
            return Err(adapter_error(format!(
                "Decompressed .apkg entry exceeds {} MiB limit",
                limit / (1024 * 1024)
            )));
        }
        Ok(out)
    }

    /// Decodes Anki 23.10+'s protobuf `MediaEntries { repeated MediaEntry entries = 1; }`
    /// where `MediaEntry { string name = 1; ... }`, returning index string -> filename.
    pub(super) fn parse_media_protobuf(bytes: &[u8]) -> HashMap<String, String> {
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

        fn skip_field(buf: &[u8], pos: &mut usize, wire_type: u64) -> Option<()> {
            match wire_type {
                0 => {
                    read_varint(buf, pos)?;
                }
                1 => {
                    *pos = pos.checked_add(8)?;
                    if *pos > buf.len() {
                        return None;
                    }
                }
                2 => {
                    let len = usize::try_from(read_varint(buf, pos)?).ok()?;
                    *pos = pos.checked_add(len)?;
                    if *pos > buf.len() {
                        return None;
                    }
                }
                5 => {
                    *pos = pos.checked_add(4)?;
                    if *pos > buf.len() {
                        return None;
                    }
                }
                _ => return None,
            }
            Some(())
        }

        fn parse_entry_name(buf: &[u8]) -> Option<String> {
            let mut pos = 0;
            while pos < buf.len() {
                let tag = read_varint(buf, &mut pos)?;
                let field_num = tag >> 3;
                let wire_type = tag & 0x7;
                if field_num == 1 && wire_type == 2 {
                    let len = usize::try_from(read_varint(buf, &mut pos)?).ok()?;
                    let end = pos.checked_add(len)?;
                    if end > buf.len() {
                        return None;
                    }
                    return String::from_utf8(buf[pos..end].to_vec()).ok();
                }
                skip_field(buf, &mut pos, wire_type)?;
            }
            None
        }

        let mut map = HashMap::new();
        let mut pos = 0;
        let mut idx = 0usize;
        while pos < bytes.len() {
            let Some(tag) = read_varint(bytes, &mut pos) else {
                break;
            };
            let field_num = tag >> 3;
            let wire_type = tag & 0x7;
            if field_num == 1 && wire_type == 2 {
                let Some(len) = read_varint(bytes, &mut pos).and_then(|l| usize::try_from(l).ok())
                else {
                    break;
                };
                let Some(end) = pos.checked_add(len) else {
                    break;
                };
                if end > bytes.len() {
                    break;
                }
                if let Some(name) = parse_entry_name(&bytes[pos..end]) {
                    map.insert(idx.to_string(), name);
                }
                idx += 1;
                pos = end;
            } else if skip_field(bytes, &mut pos, wire_type).is_none() {
                break;
            }
        }
        map
    }

    async fn load_models(pool: &SqlitePool) -> Result<HashMap<i64, AnkiModel>, Error> {
        // Newer Anki 2.1.28+ stores note types in `notetypes`, `fields`, `templates`.
        let from_tables: Result<Vec<(i64, String, Vec<u8>)>, sqlx::Error> =
            sqlx::query_as("SELECT id, name, config FROM notetypes")
                .fetch_all(pool)
                .await;
        if let Ok(notetypes) = from_tables {
            let mut models = HashMap::new();
            for (id, name, config) in notetypes {
                let field_names: Vec<String> =
                    sqlx::query_scalar("SELECT name FROM fields WHERE ntid = ? ORDER BY ord")
                        .bind(id)
                        .fetch_all(pool)
                        .await
                        .unwrap_or_default();
                let tmpl_rows: Vec<(String, Vec<u8>)> = sqlx::query_as(
                    "SELECT name, config FROM templates WHERE ntid = ? ORDER BY ord",
                )
                .bind(id)
                .fetch_all(pool)
                .await
                .unwrap_or_default();
                // Protobuf NotetypeConfig: field 1 (tag 0x08) is Kind (0 = Normal, 1 = Cloze)
                let config_cloze = config.windows(2).any(|w| w == [0x08, 0x01]);
                let tmpl_text: String = tmpl_rows
                    .iter()
                    .map(|(_, c)| String::from_utf8_lossy(c).into_owned())
                    .collect::<Vec<_>>()
                    .join("\n");
                let is_cloze = config_cloze
                    || tmpl_text.contains("{{cloze:")
                    || name.to_ascii_lowercase().contains("cloze");
                let is_typed = tmpl_text.contains("{{type:");
                let is_reversed = !is_cloze && tmpl_rows.len() >= 2;
                let optional_reverse_field = if is_reversed
                    && name.to_ascii_lowercase().contains("optional")
                    && field_names.len() >= 3
                {
                    Some(2)
                } else {
                    None
                };
                models.insert(
                    id,
                    AnkiModel {
                        is_cloze,
                        is_typed,
                        is_reversed,
                        optional_reverse_field,
                    },
                );
            }
            return Ok(models);
        }

        // Classic Anki schema: JSON in `col.models`.
        let raw: String = sqlx::query_scalar("SELECT models FROM col")
            .fetch_one(pool)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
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
            let model_type = model.get("type").and_then(Value::as_i64).unwrap_or(0);
            let tmpls = model
                .get("tmpls")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let qfmts: Vec<&str> = tmpls
                .iter()
                .filter_map(|t| t.get("qfmt").and_then(Value::as_str))
                .collect();
            let is_cloze = model_type == 1 || qfmts.iter().any(|q| q.contains("{{cloze:"));
            let is_typed = qfmts.iter().any(|q| q.contains("{{type:"));
            let is_reversed = !is_cloze && tmpls.len() >= 2;
            let field_count = model
                .get("flds")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            let optional_reverse_field = if is_reversed
                && name.to_ascii_lowercase().contains("optional")
                && field_count >= 3
            {
                Some(2)
            } else {
                None
            };
            models.insert(
                id,
                AnkiModel {
                    is_cloze,
                    is_typed,
                    is_reversed,
                    optional_reverse_field,
                },
            );
        }
        Ok(models)
    }

    async fn load_decks(pool: &SqlitePool) -> Result<HashMap<i64, String>, Error> {
        let from_table: Result<Vec<(i64, String)>, sqlx::Error> =
            sqlx::query_as("SELECT id, name FROM decks")
                .fetch_all(pool)
                .await;
        if let Ok(rows) = from_table {
            return Ok(rows.into_iter().collect());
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
                decks.insert(id, name.to_string());
            }
        }
        Ok(decks)
    }

    fn normalize_tag(raw: &str) -> Option<String> {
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

    /// Converts Anki cloze syntax `{{c1::answer}}` / `{{c1::answer::hint}}` to spares Markdown
    /// clozes `{{[o:1] answer }}` / `{{[o:1;h:hint] answer }}`.
    pub(crate) fn convert_anki_clozes(text: &str) -> (String, Vec<u32>) {
        let bytes = text.as_bytes();
        let mut out = String::with_capacity(text.len() + 32);
        let mut orders = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if text[i..].starts_with("{{c") {
                let digit_start = i + 3;
                let mut digit_end = digit_start;
                while digit_end < bytes.len() && bytes[digit_end].is_ascii_digit() {
                    digit_end += 1;
                }
                if digit_end > digit_start
                    && text[digit_end..].starts_with("::")
                    && let Ok(order) = text[digit_start..digit_end].parse::<u32>()
                    && order > 0
                {
                    let body_start = digit_end + 2;
                    // Find matching `}}`, allowing single `{`/`}` (e.g. LaTeX math `$x^{2}$`).
                    let mut depth = 0usize;
                    let mut j = body_start;
                    let mut close_pos = None;
                    while j < bytes.len() {
                        if text[j..].starts_with("{{") {
                            depth += 1;
                            j += 2;
                        } else if text[j..].starts_with("}}") {
                            if depth == 0 {
                                close_pos = Some(j);
                                break;
                            }
                            depth -= 1;
                            j += 2;
                        } else {
                            let ch = text[j..].chars().next().unwrap();
                            j += ch.len_utf8();
                        }
                    }
                    if let Some(end) = close_pos {
                        let inner = &text[body_start..end];
                        let (answer, hint) = match inner.rsplit_once("::") {
                            Some((ans, h)) if !h.trim().is_empty() => (ans, Some(h.trim())),
                            _ => (inner, None),
                        };
                        let settings = match hint {
                            Some(h) => {
                                let clean_hint =
                                    h.replace([']', ';', '\n', '\r'], " ").trim().to_string();
                                if clean_hint.is_empty() {
                                    format!("o:{order}")
                                } else {
                                    format!("o:{order};h:{clean_hint}")
                                }
                            }
                            None => format!("o:{order}"),
                        };
                        if !orders.contains(&order) {
                            orders.push(order);
                        }
                        out.push_str("{{[");
                        out.push_str(&settings);
                        out.push_str("] ");
                        out.push_str(answer);
                        out.push_str(" }}");
                        i = end + 2;
                        continue;
                    }
                }
            }
            let ch = text[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
        (out, orders)
    }

    struct MediaStore<'a> {
        zip: ZipArchive<Cursor<&'a [u8]>>,
        index: &'a HashMap<String, (String, bool)>,
        stored: HashMap<(MediaKind, String), String>,
        total_bytes: u64,
        dry_run: bool,
        warnings: Vec<String>,
    }

    impl MediaStore<'_> {
        fn resolve(&mut self, kind: MediaKind, original_name: &str) -> Option<String> {
            let key = (kind, original_name.to_string());
            if let Some(path) = self.stored.get(&key) {
                return Some(path.clone());
            }
            let (entry_name, is_zstd) = self.index.get(original_name)?.clone();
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
                    "Skipped media `{original_name}`: package media exceeds 512 MiB limit"
                ));
                return None;
            }
            let hashed_name = hashed_media_name(original_name, &bytes)?;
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
    }

    fn hashed_media_name(original: &str, bytes: &[u8]) -> Option<String> {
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

    fn decode_html_entities(input: &str) -> String {
        let mut s = input
            .replace("&nbsp;", " ")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&apos;", "'")
            .replace("&lt;", "<")
            .replace("&gt;", ">");
        // Decode numeric entities like `&#123;` or `&#x1F600;` before `&amp;` so `&amp;#39;` stays literal.
        let num_re = get_or_compile_regex(r"&#(?:x([0-9a-fA-F]+)|([0-9]+));").unwrap();
        s = num_re
            .replace_all(&s, |caps: &fancy_regex::Captures<'_, str>| {
                let code = caps
                    .get(1)
                    .and_then(|m| u32::from_str_radix(m.as_str(), 16).ok())
                    .or_else(|| caps.get(2).and_then(|m| m.as_str().parse::<u32>().ok()));
                code.and_then(char::from_u32)
                    .map_or_else(|| caps[0].to_string(), |c| c.to_string())
            })
            .into_owned();
        s.replace("&amp;", "&")
    }

    /// Converts an Anki HTML field to Markdown, resolving embedded images and `[sound:...]` clips.
    fn anki_field_to_markdown(raw: &str, media: &mut MediaStore<'_>) -> (String, Vec<TtsSetting>) {
        let (mut text, tts, _) = take_anki_tts(raw);

        // Replace `<img ... src="foo.png" ...>` with Markdown image links.
        let img_re =
            get_or_compile_regex(r#"(?i)<img\b[^>]*\bsrc\s*=\s*["']([^"']+)["'][^>]*>"#).unwrap();
        text = img_re
            .replace_all(&text, |caps: &fancy_regex::Captures<'_, str>| {
                let src = decode_html_entities(&caps[1]);
                match media.resolve(MediaKind::Image, &src) {
                    Some(path) => format!("![]({path})"),
                    None => format!("![]({src})"),
                }
            })
            .into_owned();

        // Replace `[sound:clip.mp3]` with spares audio links `[clip.mp3](<path>)`.
        let sound_re = get_or_compile_regex(r"\[sound:([^\]]+)\]").unwrap();
        text = sound_re
            .replace_all(&text, |caps: &fancy_regex::Captures<'_, str>| {
                let name = decode_html_entities(caps[1].trim());
                match media.resolve(MediaKind::Audio, &name) {
                    Some(path) => format!("[{name}]({path})"),
                    None => String::new(),
                }
            })
            .into_owned();

        // MathJax and Anki LaTeX delimiters -> Markdown math.
        let math_display_re = get_or_compile_regex(r"(?s)\\\[(.*?)\\\]").unwrap();
        text = math_display_re
            .replace_all(&text, "$$$$$1$$$$")
            .into_owned();
        let math_inline_re = get_or_compile_regex(r"(?s)\\\((.*?)\\\)").unwrap();
        text = math_inline_re.replace_all(&text, "$$$1$$").into_owned();
        let anki_latex_display_re = get_or_compile_regex(r"(?is)\[\$\$\](.*?)\[/\$\$\]").unwrap();
        text = anki_latex_display_re
            .replace_all(&text, "$$$$$1$$$$")
            .into_owned();
        let anki_latex_inline_re = get_or_compile_regex(r"(?is)\[\$\](.*?)\[/\$\]").unwrap();
        text = anki_latex_inline_re
            .replace_all(&text, "$$$1$$")
            .into_owned();
        let anki_latex_block_re = get_or_compile_regex(r"(?is)\[latex\](.*?)\[/latex\]").unwrap();
        text = anki_latex_block_re.replace_all(&text, "$1").into_owned();

        // Common HTML structure -> Markdown.
        let br_re = get_or_compile_regex(r"(?i)<br\s*/?>").unwrap();
        text = br_re.replace_all(&text, "\n").into_owned();
        let block_end_re = get_or_compile_regex(r"(?i)</(?:div|p|tr|h[1-6]|blockquote)>").unwrap();
        text = block_end_re.replace_all(&text, "\n").into_owned();
        let li_re = get_or_compile_regex(r"(?i)<li\b[^>]*>").unwrap();
        text = li_re.replace_all(&text, "\n- ").into_owned();
        let bold_re =
            get_or_compile_regex(r"(?is)<(?:b|strong)\b[^>]*>(.*?)</(?:b|strong)>").unwrap();
        text = bold_re.replace_all(&text, "**$1**").into_owned();
        let italic_re = get_or_compile_regex(r"(?is)<(?:i|em)\b[^>]*>(.*?)</(?:i|em)>").unwrap();
        text = italic_re.replace_all(&text, "*$1*").into_owned();
        let code_re = get_or_compile_regex(r"(?is)<code\b[^>]*>(.*?)</code>").unwrap();
        text = code_re.replace_all(&text, "`$1`").into_owned();

        // Strip any remaining HTML tags (but keep `<...>` only if it doesn't look like an HTML tag).
        let tag_re = get_or_compile_regex(r"(?s)</?[a-zA-Z][^>]*>").unwrap();
        text = tag_re.replace_all(&text, "").into_owned();

        text = decode_html_entities(&text);

        // Collapse excessive blank lines.
        let multi_nl_re = get_or_compile_regex(r"\n{3,}").unwrap();
        text = multi_nl_re.replace_all(&text, "\n\n").into_owned();
        (text.trim().to_string(), tts)
    }

    struct ConvertedNote {
        anki_note_id: i64,
        request: CreateNoteRequest,
        /// Maps Anki `card.ord` -> spares 1-based card order.
        ord_to_order: HashMap<i64, u32>,
    }

    #[allow(clippy::too_many_lines)]
    fn convert_note(
        row: &ApkgNoteRow,
        model: Option<&AnkiModel>,
        note_cards: &[&ApkgCardRow],
        decks: &HashMap<i64, String>,
        extra_tag: Option<&str>,
        media: &mut MediaStore<'_>,
    ) -> Option<ConvertedNote> {
        let raw_fields: Vec<&str> = row.flds.split('\u{1f}').collect();
        let mut fields = Vec::with_capacity(raw_fields.len());
        let mut tts_settings = Vec::new();
        for f in raw_fields {
            let (converted, tts) = anki_field_to_markdown(f, media);
            fields.push(converted);
            tts_settings.extend(tts);
        }

        let first_field = fields.first().map_or("", String::as_str);
        // Skip Anki 2.1 compatibility placeholder note when someone exports an empty/stub anki2.
        if first_field.contains("Please update to the latest Anki version") {
            return None;
        }

        let has_anki_cloze = first_field.contains("{{c") && first_field.contains("::");
        let is_cloze = model.is_some_and(|m| m.is_cloze) || has_anki_cloze;

        let (note_data, ord_to_order) = if is_cloze {
            let (mut body, orders) = convert_anki_clozes(first_field);
            if orders.is_empty() {
                return None;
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
            let optional_rev_idx = model.and_then(|m| m.optional_reverse_field);
            let back_parts: Vec<&str> = fields
                .iter()
                .enumerate()
                .skip(1)
                .filter(|(idx, s)| !s.is_empty() && Some(*idx) != optional_rev_idx)
                .map(|(_, s)| s.as_str())
                .collect();
            let back = back_parts.join("\n\n");
            if front.is_empty() && back.is_empty() {
                return None;
            }
            let has_reverse = model.is_some_and(|m| m.is_reversed)
                && (optional_rev_idx
                    .is_none_or(|idx| fields.get(idx).is_some_and(|s| !s.is_empty()))
                    || note_cards.iter().any(|c| c.ord > 0));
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
        // Map deck names (skipping Default and spares) to tags.
        let mut deck_ids: Vec<i64> = note_cards.iter().map(|c| c.did).collect();
        deck_ids.sort_unstable();
        deck_ids.dedup();
        for did in deck_ids {
            if let Some(deck_name) = decks.get(&did)
                && !deck_name.eq_ignore_ascii_case("default")
                && !deck_name.eq_ignore_ascii_case("spares")
            {
                push_tag(deck_name);
            }
        }
        if let Some(tag) = extra_tag {
            push_tag(tag);
        }

        let mut custom_data = Map::new();
        custom_data.insert(
            format!("{ANKI_ADAPTER_NAME}-{NOTE_ID_KEY}"),
            Value::String(row.id.to_string()),
        );
        if let Some(tts) = tts_settings.first() {
            custom_data.insert(TtsSetting::KEY.to_string(), Value::String(tts.to_string()));
        }

        let all_suspended = !note_cards.is_empty() && note_cards.iter().all(|c| c.queue == -1);
        Some(ConvertedNote {
            anki_note_id: row.id,
            request: CreateNoteRequest {
                data: note_data,
                keywords: Vec::new(),
                tags,
                is_suspended: all_suspended,
                custom_data,
            },
            ord_to_order,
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
        let anki_pool = SqlitePool::connect(&format!("sqlite://{}", anki_db_path.display()))
            .await
            .map_err(|e| Error::Sqlx { source: e })?;

        let models = load_models(&anki_pool).await?;
        let decks = load_decks(&anki_pool).await?;

        let note_rows: Vec<ApkgNoteRow> =
            sqlx::query_as("SELECT id, mid, flds, tags FROM notes ORDER BY id ASC")
                .fetch_all(&anki_pool)
                .await
                .map_err(|e| Error::Sqlx { source: e })?;
        let card_rows: Vec<ApkgCardRow> = sqlx::query_as(
            "SELECT id, nid, did, ord, queue, flags, data FROM cards ORDER BY nid ASC, ord ASC, id ASC",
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
        };

        let mut converted = Vec::new();
        let mut skipped_notes = 0usize;
        for row in &note_rows {
            let note_cards = cards_by_note.get(&row.id).map_or(&[][..], Vec::as_slice);
            if let Some(note) = convert_note(
                row,
                models.get(&row.mid),
                note_cards,
                &decks,
                options.tag.as_deref(),
                &mut media,
            ) {
                converted.push(note);
            } else {
                skipped_notes += 1;
            }
        }

        let media_count = media.stored.len();
        let mut warnings = media.warnings;
        if converted.is_empty() {
            anki_pool.close().await;
            return Ok(ImportApkgResponse {
                skipped_notes,
                warnings,
                ..ImportApkgResponse::default()
            });
        }

        let all_parsers = get_all_parsers();
        if options.dry_run {
            let md = crate::parsers::find_parser("markdown", &all_parsers)?;
            let mut card_count = 0usize;
            for note in &converted {
                if let Ok(cards) =
                    crate::parsers::get_cards(md.as_ref(), None, &note.request.data, false, false)
                {
                    card_count += cards.len();
                }
            }
            let review_count: i64 = if options.with_history {
                sqlx::query_scalar("SELECT COUNT(*) FROM revlog WHERE ease BETWEEN 1 AND 4")
                    .fetch_one(&anki_pool)
                    .await
                    .unwrap_or(0)
            } else {
                0
            };
            anki_pool.close().await;
            return Ok(ImportApkgResponse {
                note_count: converted.len(),
                card_count,
                review_count: usize::try_from(review_count).unwrap_or(0),
                media_count,
                skipped_notes,
                parsers_added: Vec::new(),
                event_ids: Vec::new(),
                warnings,
            });
        }

        let mut parsers_added = Vec::new();
        let md_parser_id = parser_id(db, "markdown", &mut parsers_added).await?;

        // Filter out notes that fail to produce cards (rather than aborting an entire deck).
        let md_parser = crate::parsers::find_parser("markdown", &all_parsers)?;
        let mut valid_converted = Vec::with_capacity(converted.len());
        for note in converted {
            match crate::parsers::get_cards(
                md_parser.as_ref(),
                None,
                &note.request.data,
                false,
                false,
            ) {
                Ok(cards) if !cards.is_empty() => valid_converted.push(note),
                Ok(_) => {
                    skipped_notes += 1;
                    warnings.push(format!(
                        "Skipped Anki note {}: produced no cards",
                        note.anki_note_id
                    ));
                }
                Err(e) => {
                    skipped_notes += 1;
                    warnings.push(format!("Skipped Anki note {}: {e}", note.anki_note_id));
                }
            }
        }
        if valid_converted.is_empty() {
            anki_pool.close().await;
            return Ok(ImportApkgResponse {
                skipped_notes,
                parsers_added,
                warnings,
                ..ImportApkgResponse::default()
            });
        }

        let requests: Vec<CreateNoteRequest> =
            valid_converted.iter().map(|c| c.request.clone()).collect();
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

        let mut card_count = 0usize;
        let mut review_count = 0usize;
        for (conv, created_note) in valid_converted.iter().zip(&created.notes) {
            let spares_cards: Vec<Card> =
                sqlx::query_as(r#"SELECT * FROM card WHERE note_id = ? ORDER BY "order" ASC"#)
                    .bind(created_note.id)
                    .fetch_all(db)
                    .await
                    .map_err(|e| Error::Sqlx { source: e })?;
            card_count += spares_cards.len();

            if !options.with_history {
                continue;
            }
            let by_order: BTreeMap<u32, &Card> =
                spares_cards.iter().map(|c| (c.order, c)).collect();
            let anki_cards = cards_by_note
                .get(&conv.anki_note_id)
                .map_or(&[][..], Vec::as_slice);
            for (idx, anki_card) in anki_cards.iter().enumerate() {
                let target_card = conv
                    .ord_to_order
                    .get(&anki_card.ord)
                    .and_then(|o| by_order.get(o).copied())
                    .or_else(|| spares_cards.get(idx));
                let Some(card) = target_card else {
                    continue;
                };

                let card_data: Value = serde_json::from_str(&anki_card.data).unwrap_or(Value::Null);
                let desired_retention = card_data
                    .get("dr")
                    .and_then(Value::as_f64)
                    .filter(|dr| (0.7..=0.99).contains(dr));
                let special_state = match anki_card.queue {
                    -1 => Some(Some(SpecialStateUpdate::Suspended)),
                    -2 => Some(Some(SpecialStateUpdate::Buried)),
                    _ => None,
                };
                let flag = u8::try_from(anki_card.flags & 7)
                    .ok()
                    .and_then(crate::model::CardFlag::from_u8)
                    .filter(|f| *f != crate::model::CardFlag::None);
                if desired_retention.is_some_and(|dr| (dr - DEFAULT_DESIRED_RETENTION).abs() > 1e-9)
                    || special_state.is_some()
                    || flag.is_some()
                {
                    update_cards(
                        db,
                        UpdateCardsRequest {
                            selector: CardsSelector::Ids(vec![card.id]),
                            desired_retention,
                            special_state,
                            due: None,
                            flag,
                            tags: UpdateTags::None,
                        },
                        card.created_at,
                        false,
                    )
                    .await?;
                }

                let revlog_rows: Vec<DbRevLogRow> =
                    sqlx::query_as("SELECT * FROM revlog WHERE cid = ? ORDER BY id ASC")
                        .bind(anki_card.id)
                        .fetch_all(&anki_pool)
                        .await
                        .map_err(|e| Error::Sqlx { source: e })?;
                match parse_anki_revlog_rows(&revlog_rows, card.id) {
                    Ok(reviews) => {
                        for (rating_submission, reviewed_at) in reviews {
                            submit_study_action(
                                db,
                                SubmitStudyActionRequest {
                                    scheduler_name: "fsrs".to_string(),
                                    action: StudyAction::Rate(rating_submission),
                                    action_id: Some(crate::api::review::new_action_id()),
                                },
                                reviewed_at,
                            )
                            .await?;
                            review_count += 1;
                        }
                    }
                    Err(e) => warnings.push(format!(
                        "Skipped reviews for Anki card {}: {e}",
                        anki_card.id
                    )),
                }
            }
        }

        anki_pool.close().await;
        Ok(ImportApkgResponse {
            note_count: created.notes.len(),
            card_count,
            review_count,
            media_count,
            skipped_notes,
            parsers_added,
            event_ids: created.event_id.into_iter().collect(),
            warnings,
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::api::note::export_cards::CardExportFormat;
        use crate::api::note::export_cards::ExportCardsRequest;
        use crate::api::note::export_cards::export_cards;

        #[test]
        fn convert_anki_clozes_preserves_orders_hints_and_math() {
            let (out, orders) = convert_anki_clozes(
                "The capital of {{c1::France::country}} is {{c2::Paris}} and $e^{i\\pi} = {{c1::-1}}$",
            );
            assert_eq!(
                out,
                "The capital of {{[o:1;h:country] France }} is {{[o:2] Paris }} and $e^{i\\pi} = {{[o:1] -1 }}$"
            );
            assert_eq!(orders, vec![1, 2]);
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
                    dry_run: false,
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
pub use native::import_apkg;
