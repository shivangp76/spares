//! The client's half of a normal sync: merging the server's changes into the local database.
//!
//! [`merge_pulled`] runs inside the transaction that also marks what to push (see
//! [`super::run`]), with the triggers off. It writes every row it takes from the server with the
//! pull's usn, and every row the server has to receive (local changes, merge results) with
//! `usn = -1`, so the push is simply everything dirty afterwards.
//!
//! The client merges and pushes the result, so the server never re-parses notes and card ids are
//! the same on both sides. *Base* means the `sync_base` row, or the local row if it isn't dirty. A
//! dirty row with no base was already pushed in a sync that didn't finish, so the remote version
//! is the base and the local version wins.
//!
//! # Merge rules
//!
//! Nothing is decided by timestamps when only one side changed something, and nothing is
//! discarded: a conflict keeps the local text, stores the other in `sync_conflict` and tags the
//! note `sync-conflict` (see [`super::conflicts`]).
//!
//! | Situation | Result |
//! |---|---|
//! | Changed on one side only | That side's version, whatever its timestamp. |
//! | Note text changed on both sides | Line-based three-way merge (`diffy`) with card orders replaced by card ids (see `super::orders`). If that conflicts, the plain texts are tried too. |
//! | Same lines edited on both sides, or a merged text that no longer parses | Keep the local text. Store base, local and remote in `sync_conflict` and tag the note `sync-conflict`. |
//! | Note tags, non-embedded keywords, card tags | Set merge: additions and removals from either side applied. |
//! | Note and card `custom_data` | Key by key. A key both sides changed: local for notes, the newer change for cards. |
//! | Note `parser_id`, `created_at` | Three-way; local wins a conflict. |
//! | review_log | Union. A log keeps its card and tag where either side still has them. One an undo took back on either side (its grave) is deleted on both. |
//! | Card scheduling (`due`, `stability`, `stability_fast`, `difficulty`, `state`) | As a whole from the side that changed it. Both changed: the side with the newer review, else the newer change. If both reviewed, the memory state is replayed from the merged logs. |
//! | Card `special_state`, `desired_retention` | Three-way; the newer change wins a conflict. |
//! | Card `order`, `back_type`, `note_id` | Follow the note text ([`reconcile_cards`]). |
//! | Note deleted on one side, edited on the other | The edit wins: the note is kept (its cards and reviews are sent back), tagged `sync-conflict`, with a `sync_conflict` row. A review doesn't count as an edit. |
//! | Note deleted on one side, not edited on the other | Deleted. |
//! | Card deleted on one side | Deleted, even if the other side reviewed it (its reviews stay, unlinked). A card's existence follows its note's text. |
//! | Tag or parser deleted on one side, changed on the other | Kept, and sent back. A parser still used by notes is kept too. |
//! | Tag and parser fields | Three-way per field; the newer change wins a tag conflict. |
//! | Both sides have a tag with the same name | The local tag is folded into the server's (notes, cards, review logs, filtered-tag scheduler data) and deleted. |
//! | Both sides have a parser with the same name | Sync stops with a message. |
//! | Saved search deleted on one side, changed on the other | Kept, and sent back. |
//! | Saved search name and query | Three-way per field; the newer change wins a conflict. |
//! | Both sides have a saved search with the same name | One is left, under the server's id, with the newer query. |

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashMap;

use chrono::DateTime;
use chrono::Utc;
use serde_json::Value;
use sqlx::SqliteConnection;

use super::SyncKind;
use super::apply::Applied;
use super::apply::delete_row;
use super::apply::insert_grave;
use super::apply::insert_saved_search;
use super::apply::mark_dirty;
use super::apply::release_live_keys;
use super::apply::remove_grave;
use super::apply::remove_saved_searches;
use super::apply::upsert_card;
use super::apply::upsert_note;
use super::apply::upsert_parser;
use super::apply::upsert_review_log;
use super::apply::upsert_sync_conflict;
use super::apply::upsert_tag;
use super::apply::write_settings;
use super::merge::Side;
use super::merge::TextMerge;
use super::merge::f64_eq;
use super::merge::merge_json;
use super::merge::merge_sets;
use super::merge::merge_text;
use super::merge::merge3_or;
use super::orders;
use super::records::CardRecord;
use super::records::Changes;
use super::records::ConflictSide;
use super::records::Grave;
use super::records::NoteRecord;
use super::records::ParserRecord;
use super::records::SavedSearchRecord;
use super::records::SettingsRecord;
use super::records::TagRecord;
use super::records::has_grave;
use super::records::read_base;
use super::records::read_card;
use super::records::read_note;
use super::records::read_parser;
use super::records::read_saved_search;
use super::records::read_tag;
use super::records::read_usn;
use crate::Error;
use crate::api::fetch_review_logs_for_replay;
use crate::api::note::create_cards_on;
use crate::api::preset::CardConfigs;
use crate::api::tag::DEFAULT_TAG_AUTO_DELETE;
use crate::config::read_external_config;
use crate::ids::IdTable;
use crate::ids::next_id;
use crate::model::Card;
use crate::model::CardId;
use crate::model::NoteId;
use crate::model::ReviewLogKind;
use crate::model::SpecialState;
use crate::model::TagId;
use crate::parsers::add_order_to_note_data;
use crate::parsers::get_all_parsers;
use crate::schedulers::get_default_scheduler_name;
use crate::schedulers::get_scheduler_from_string;

async fn parser_of(
    conn: &mut SqliteConnection,
    parser_id: i64,
) -> Result<Box<dyn crate::parsers::Parseable>, Error> {
    crate::parsers::find_parser_on(conn, parser_id, &get_all_parsers()).await
}

/// The tag put on notes that need a look after a sync: a text conflict, or an edit on one side
/// of a note the other side deleted.
pub const SYNC_CONFLICT_TAG: &str = "sync-conflict";

fn sqlx_error(e: sqlx::Error) -> Error {
    Error::Sqlx { source: e }
}

/// What merging the server's changes did locally.
#[derive(Debug, Default)]
pub struct MergeOutcome {
    pub applied: Applied,
    /// Notes now tagged `sync-conflict`.
    pub conflicts: BTreeSet<NoteId>,
}

struct CardMaps {
    base: HashMap<u32, CardId>,
    local: HashMap<u32, CardId>,
    remote: HashMap<u32, CardId>,
}

struct Merger<'a> {
    conn: &'a mut SqliteConnection,
    pulled: &'a Changes,
    usn: i64,
    now: DateTime<Utc>,
    outcome: MergeOutcome,
    /// Notes deleted here and edited there, which come back.
    resurrected: BTreeSet<NoteId>,
    /// Notes whose text both sides changed, with the text they end up with.
    reconcile: BTreeMap<NoteId, String>,
    /// Cards reviewed on both sides, whose memory state is replayed from the merged reviews.
    replay: BTreeSet<CardId>,
}

/// Merges `pulled`, the server's changes since the last sync, into the local database, which
/// `conn` has in a transaction with the triggers off. `usn` is the pull's.
pub async fn merge_pulled(
    conn: &mut SqliteConnection,
    pulled: &Changes,
    usn: i64,
    now: DateTime<Utc>,
) -> Result<MergeOutcome, Error> {
    let mut merger = Merger {
        conn,
        pulled,
        usn,
        now,
        outcome: MergeOutcome::default(),
        resurrected: BTreeSet::new(),
        reconcile: BTreeMap::new(),
        replay: BTreeSet::new(),
    };
    for record in &pulled.parsers {
        merger.merge_parser(record).await?;
    }
    for record in &pulled.tags {
        merger.merge_tag(record).await?;
    }
    merger.merge_saved_searches().await?;
    merger.merge_settings().await?;
    for grave in pulled.graves.iter().filter(|g| g.kind == SyncKind::Note) {
        merger
            .apply_note_grave(NoteId::from_packed(grave.oid))
            .await?;
    }
    let note_ids: Vec<NoteId> = pulled.notes.iter().map(|n| n.id).collect();
    release_live_keys(merger.conn, &note_ids).await?;
    for record in &pulled.notes {
        merger.merge_note(record).await?;
    }
    for record in &pulled.cards {
        merger.merge_card(record).await?;
    }
    for record in &pulled.review_logs {
        // One an undo here took back stays gone, and its grave is pushed
        if !has_grave(merger.conn, SyncKind::ReviewLog, record.id).await? {
            upsert_review_log(merger.conn, record, usn).await?;
        }
    }
    // One an undo there took back, before the cards' memory states are replayed from their logs
    for grave in pulled
        .graves
        .iter()
        .filter(|g| g.kind == SyncKind::ReviewLog)
    {
        delete_row(merger.conn, grave.kind, grave.oid).await?;
    }
    for record in &pulled.conflicts {
        if !has_grave(merger.conn, SyncKind::SyncConflict, record.id).await? {
            upsert_sync_conflict(merger.conn, record, usn).await?;
        }
    }
    for grave in pulled
        .graves
        .iter()
        .filter(|g| g.kind == SyncKind::SyncConflict)
    {
        delete_row(merger.conn, grave.kind, grave.oid).await?;
    }
    merger.replay_cards().await?;
    for grave in pulled.graves.iter().filter(|g| g.kind == SyncKind::Card) {
        merger.apply_card_grave(grave.oid).await?;
    }
    let reconcile = std::mem::take(&mut merger.reconcile);
    for (note_id, text) in reconcile {
        reconcile_cards(merger.conn, note_id, &text, now).await?;
        merger.outcome.applied.notes_changed.insert(note_id);
        // `merge_note` wrote it dirty, with this side's text for `reconcile_cards` to replace. If
        // that made it the server's, it isn't sent back: a delete there would then be taken for
        // an edit here.
        let remote = pulled.notes.iter().find(|note| note.id == note_id);
        if remote.is_some() && read_note(merger.conn, note_id).await?.as_ref() == remote {
            sqlx::query("UPDATE note SET usn = ? WHERE id = ?")
                .bind(usn)
                .bind(note_id)
                .execute(&mut *merger.conn)
                .await
                .map_err(sqlx_error)?;
        }
    }
    for grave in pulled.graves.iter().filter(|g| g.kind == SyncKind::Tag) {
        merger.apply_tag_grave(grave.oid).await?;
    }
    for grave in pulled.graves.iter().filter(|g| g.kind == SyncKind::Parser) {
        merger.apply_parser_grave(grave.oid).await?;
    }
    let mut outcome = merger.outcome;
    let deleted = outcome.applied.notes_deleted.clone();
    outcome
        .applied
        .notes_changed
        .retain(|id| !deleted.contains(id));
    Ok(outcome)
}

impl Merger<'_> {
    async fn is_dirty(&mut self, kind: SyncKind, id: i64) -> Result<bool, Error> {
        Ok(read_usn(self.conn, kind, id).await? == Some(-1))
    }

    /// The usn a merged row is written with: the pull's if it is what the server has, otherwise
    /// dirty, so it is pushed.
    fn usn_for<T: PartialEq>(&self, merged: &T, remote: &T) -> i64 {
        if merged == remote { self.usn } else { -1 }
    }

    async fn merge_parser(&mut self, remote: &ParserRecord) -> Result<(), Error> {
        let merged = match read_parser(self.conn, remote.id).await? {
            Some(local) if self.is_dirty(SyncKind::Parser, remote.id).await? => {
                let base = read_base(self.conn, SyncKind::Parser, remote.id)
                    .await?
                    .unwrap_or_else(|| remote.clone());
                ParserRecord {
                    id: remote.id,
                    name: merge3_or(&base.name, &local.name, &remote.name, Side::Local),
                    config: merge_json(&base.config, &local.config, &remote.config, Side::Local).0,
                }
            }
            _ => remote.clone(),
        };
        remove_grave(
            self.conn,
            Grave {
                kind: SyncKind::Parser,
                oid: remote.id,
            },
        )
        .await?;
        let usn = self.usn_for(&merged, remote);
        upsert_parser(self.conn, &merged, usn).await
    }

    /// Merges the collection's settings the server sent. Changed here too since the last sync,
    /// the two texts are merged key by key against the last synced one (see
    /// [`crate::settings::merge3`]), a key both changed taking the newer side's value. A merge
    /// that isn't a valid set of settings (two changes that only clash together) takes the newer
    /// side's text whole.
    async fn merge_settings(&mut self) -> Result<(), Error> {
        let Some(remote) = &self.pulled.settings else {
            return Ok(());
        };
        let before = crate::settings::read_text(self.conn)
            .await?
            .unwrap_or_default();
        let local: Option<(String, Option<String>, i64, i64)> = sqlx::query_as(
            "SELECT text, base, updated_at, usn FROM collection_settings WHERE id = 1",
        )
        .fetch_optional(&mut *self.conn)
        .await
        .map_err(sqlx_error)?;
        let merged = match local {
            Some((text, base, updated_at, -1)) if text != remote.text => {
                let base = base.unwrap_or_else(|| remote.text.clone());
                let prefer = if remote.updated_at > updated_at {
                    crate::settings::Prefer::Remote
                } else {
                    crate::settings::Prefer::Local
                };
                let merged = crate::settings::merge3(&base, &text, &remote.text, prefer)
                    .ok()
                    .map(|(merged, _)| merged)
                    .filter(|merged| {
                        crate::config::parse_forward_compatible(merged, "the merged settings")
                            .is_ok()
                    });
                let text = merged.unwrap_or_else(|| match prefer {
                    crate::settings::Prefer::Remote => remote.text.clone(),
                    crate::settings::Prefer::Local => text,
                });
                SettingsRecord {
                    text,
                    updated_at: updated_at.max(remote.updated_at),
                }
            }
            _ => remote.clone(),
        };
        // Still to be pushed if it isn't the server's, with the server's as the base
        let (usn, base) = if merged.text == remote.text {
            (self.usn, None)
        } else {
            (-1, Some(remote.text.as_str()))
        };
        let merged = if usn == self.usn {
            remote.clone()
        } else {
            merged
        };
        self.outcome.applied.render_settings_changed |=
            crate::settings::changes_rendering(&before, &merged.text);
        write_settings(self.conn, &merged, usn, base).await
    }

    /// Merges the saved searches the server sent, after its deletes of them, so that a search can
    /// take the name of one deleted over there.
    async fn merge_saved_searches(&mut self) -> Result<(), Error> {
        let pulled = self.pulled;
        for grave in pulled
            .graves
            .iter()
            .filter(|g| g.kind == SyncKind::SavedSearch)
        {
            // Changed here: the search is kept, and sent back.
            if !self.is_dirty(SyncKind::SavedSearch, grave.oid).await? {
                delete_row(self.conn, SyncKind::SavedSearch, grave.oid).await?;
            }
        }
        let mut merged = Vec::with_capacity(pulled.saved_searches.len());
        for remote in &pulled.saved_searches {
            merged.push(match read_saved_search(self.conn, remote.id).await? {
                Some(local) if self.is_dirty(SyncKind::SavedSearch, remote.id).await? => {
                    let base = read_base(self.conn, SyncKind::SavedSearch, remote.id)
                        .await?
                        .unwrap_or_else(|| remote.clone());
                    let prefer = if remote.updated_at > local.updated_at {
                        Side::Remote
                    } else {
                        Side::Local
                    };
                    SavedSearchRecord {
                        id: remote.id,
                        name: merge3_or(&base.name, &local.name, &remote.name, prefer),
                        query: merge3_or(&base.query, &local.query, &remote.query, prefer),
                        created_at: local.created_at.min(remote.created_at),
                        updated_at: local.updated_at.max(remote.updated_at),
                    }
                }
                _ => remote.clone(),
            });
        }
        remove_saved_searches(self.conn, &merged).await?;
        for (mut record, remote) in merged.into_iter().zip(&pulled.saved_searches) {
            remove_grave(
                self.conn,
                Grave {
                    kind: SyncKind::SavedSearch,
                    oid: record.id,
                },
            )
            .await?;
            // Both sides saved a search under this name. Names are unique, so the one here is
            // folded into the server's, and the newer query is kept.
            let clash: Option<SavedSearchRecord> = sqlx::query_as(
                "SELECT id, name, query, created_at, updated_at FROM saved_search
                 WHERE name = ? AND id != ?",
            )
            .bind(&record.name)
            .bind(record.id)
            .fetch_optional(&mut *self.conn)
            .await
            .map_err(sqlx_error)?;
            if let Some(other) = clash {
                if other.updated_at > record.updated_at {
                    record.query = other.query;
                }
                record.created_at = record.created_at.min(other.created_at);
                record.updated_at = record.updated_at.max(other.updated_at);
                let grave = Grave {
                    kind: SyncKind::SavedSearch,
                    oid: other.id,
                };
                delete_row(self.conn, grave.kind, grave.oid).await?;
                insert_grave(self.conn, grave, -1).await?;
            }
            let usn = self.usn_for(&record, remote);
            insert_saved_search(self.conn, &record, usn).await?;
        }
        Ok(())
    }

    async fn merge_tag(&mut self, remote: &TagRecord) -> Result<(), Error> {
        let merged = match read_tag(self.conn, remote.id).await? {
            Some(local) if self.is_dirty(SyncKind::Tag, remote.id).await? => {
                let base = read_base(self.conn, SyncKind::Tag, remote.id)
                    .await?
                    .unwrap_or_else(|| remote.clone());
                let prefer = if remote.updated_at > local.updated_at {
                    Side::Remote
                } else {
                    Side::Local
                };
                TagRecord {
                    id: remote.id,
                    name: merge3_or(&base.name, &local.name, &remote.name, prefer),
                    description: merge3_or(
                        &base.description,
                        &local.description,
                        &remote.description,
                        prefer,
                    ),
                    query: merge3_or(&base.query, &local.query, &remote.query, prefer),
                    auto_delete: merge3_or(
                        &base.auto_delete,
                        &local.auto_delete,
                        &remote.auto_delete,
                        prefer,
                    ),
                    reschedule: merge3_or(
                        &base.reschedule,
                        &local.reschedule,
                        &remote.reschedule,
                        prefer,
                    ),
                    created_at: local.created_at.min(remote.created_at),
                    updated_at: local.updated_at.max(remote.updated_at),
                }
            }
            _ => remote.clone(),
        };
        remove_grave(
            self.conn,
            Grave {
                kind: SyncKind::Tag,
                oid: remote.id,
            },
        )
        .await?;
        let usn = self.usn_for(&merged, remote);
        upsert_tag(self.conn, &merged, usn).await?;
        // Both sides created a tag with this name (a review snapshot, `sync-conflict`, or simply
        // the same new tag). Tag names are unique, so the local one is folded into the server's.
        let clashes: Vec<TagId> =
            sqlx::query_scalar("SELECT id FROM tag WHERE name = ? AND id != ?")
                .bind(&merged.name)
                .bind(merged.id)
                .fetch_all(&mut *self.conn)
                .await
                .map_err(sqlx_error)?;
        for clash in clashes {
            self.fold_tag_into(clash, merged.id).await?;
        }
        Ok(())
    }

    /// Moves everything tagged `from` to `into` and deletes `from`, as a local change.
    async fn fold_tag_into(&mut self, from: TagId, into: TagId) -> Result<(), Error> {
        let note_ids: Vec<i64> =
            sqlx::query_scalar("SELECT note_id FROM note_tag WHERE tag_id = ?")
                .bind(from)
                .fetch_all(&mut *self.conn)
                .await
                .map_err(sqlx_error)?;
        mark_dirty(self.conn, SyncKind::Note, &note_ids).await?;
        let key = from.to_string();
        let card_ids: Vec<i64> = sqlx::query_scalar(
            "SELECT card_id FROM card_tag WHERE tag_id = ?
             UNION SELECT id FROM card
             WHERE json_extract(custom_data, '$.' || json_quote(?)) IS NOT NULL",
        )
        .bind(from)
        .bind(&key)
        .fetch_all(&mut *self.conn)
        .await
        .map_err(sqlx_error)?;
        mark_dirty(self.conn, SyncKind::Card, &card_ids).await?;
        for statement in [
            "INSERT OR IGNORE INTO note_tag (note_id, tag_id)
             SELECT note_id, ?2 FROM note_tag WHERE tag_id = ?1",
            "INSERT OR IGNORE INTO card_tag (card_id, tag_id)
             SELECT card_id, ?2 FROM card_tag WHERE tag_id = ?1",
            // Filtered-tag scheduler data is kept per tag id.
            "UPDATE card SET custom_data = json_set(
                 json_remove(custom_data, '$.' || json_quote(CAST(?1 AS TEXT))),
                 '$.' || json_quote(CAST(?2 AS TEXT)),
                 json_extract(custom_data, '$.' || json_quote(CAST(?1 AS TEXT))))
             WHERE json_extract(custom_data, '$.' || json_quote(CAST(?1 AS TEXT))) IS NOT NULL",
            "UPDATE review_log SET tag_id = ?2, usn = -1 WHERE tag_id = ?1",
        ] {
            sqlx::query(statement)
                .bind(from)
                .bind(into)
                .execute(&mut *self.conn)
                .await
                .map_err(sqlx_error)?;
        }
        delete_row(self.conn, SyncKind::Tag, from).await?;
        insert_grave(
            self.conn,
            Grave {
                kind: SyncKind::Tag,
                oid: from,
            },
            -1,
        )
        .await?;
        self.outcome
            .applied
            .notes_changed
            .extend(note_ids.into_iter().map(NoteId::from_packed));
        Ok(())
    }

    /// The `sync-conflict` tag's id, creating the tag if needed.
    async fn conflict_tag(&mut self) -> Result<TagId, Error> {
        let existing: Option<TagId> = sqlx::query_scalar("SELECT id FROM tag WHERE name = ?")
            .bind(SYNC_CONFLICT_TAG)
            .fetch_optional(&mut *self.conn)
            .await
            .map_err(sqlx_error)?;
        if let Some(id) = existing {
            return Ok(id);
        }
        let id = next_id(self.conn, IdTable::Tag).await?;
        let now = self.now.timestamp();
        upsert_tag(
            self.conn,
            &TagRecord {
                id,
                name: SYNC_CONFLICT_TAG.to_string(),
                description: "Notes that need a look after a sync. Resolve them on the Conflicts \
                              page or with `spares sync conflicts`."
                    .to_string(),
                query: None,
                auto_delete: i64::from(DEFAULT_TAG_AUTO_DELETE),
                reschedule: 1,
                created_at: now,
                updated_at: now,
            },
            -1,
        )
        .await?;
        Ok(id)
    }

    /// Records a conflict on `note_id` and tags it, as a local change. A missing side is one
    /// that deleted the note.
    async fn record_conflict(
        &mut self,
        note_id: NoteId,
        base: Option<&NoteRecord>,
        local: Option<&NoteRecord>,
        remote: Option<&NoteRecord>,
    ) -> Result<(), Error> {
        let maps = self.card_maps(note_id).await?;
        let side = |record: Option<&NoteRecord>, cards: &HashMap<u32, CardId>| {
            record.map(|note| ConflictSide {
                note: note.clone(),
                cards: cards.iter().map(|(order, id)| (*order, *id)).collect(),
            })
        };
        let json =
            |side: Option<ConflictSide>| serde_json::to_string(&side).expect("records serialize");
        let id = next_id(self.conn, IdTable::SyncConflict).await?;
        let replica = crate::config::get_replica()
            .ok()
            .map(|r| i64::from(r.number()));
        sqlx::query(
            "INSERT INTO sync_conflict (id, note_id, base, local, remote, created_at, replica, usn)
             VALUES (?, ?, ?, ?, ?, ?, ?, -1)",
        )
        .bind(id)
        .bind(note_id)
        .bind(side(base, &maps.base).map(|b| json(Some(b))))
        .bind(json(side(local, &maps.local)))
        .bind(json(side(remote, &maps.remote)))
        .bind(self.now.timestamp())
        .bind(replica)
        .execute(&mut *self.conn)
        .await
        .map_err(sqlx_error)?;
        let tag_id = self.conflict_tag().await?;
        mark_dirty(self.conn, SyncKind::Note, &[note_id.packed()]).await?;
        sqlx::query("INSERT OR IGNORE INTO note_tag (note_id, tag_id) VALUES (?, ?)")
            .bind(note_id)
            .bind(tag_id)
            .execute(&mut *self.conn)
            .await
            .map_err(sqlx_error)?;
        self.outcome.conflicts.insert(note_id);
        self.outcome.applied.notes_changed.insert(note_id);
        Ok(())
    }

    /// Which card each order of a note names: here now, on the server now, and at the last sync
    /// (the unchanged cards, and the synced version of those changed or deleted since).
    async fn card_maps(&mut self, note_id: NoteId) -> Result<CardMaps, Error> {
        let local =
            sqlx::query_as::<_, (u32, CardId)>(r#"SELECT "order", id FROM card WHERE note_id = ?"#)
                .bind(note_id)
                .fetch_all(&mut *self.conn)
                .await
                .map_err(sqlx_error)?
                .into_iter()
                .collect();
        let remote = self
            .pulled
            .cards
            .iter()
            .filter(|card| card.note_id == note_id)
            .filter_map(|card| Some((u32::try_from(card.order).ok()?, card.id)))
            .collect();
        let base = sqlx::query_as::<_, (u32, CardId)>(
            r#"SELECT "order", id FROM card WHERE note_id = ?1 AND usn != -1
               UNION ALL
               SELECT json_extract(snapshot, '$.order'), oid FROM sync_base
               WHERE kind = 'card' AND json_extract(snapshot, '$.note_id') = ?1"#,
        )
        .bind(note_id)
        .fetch_all(&mut *self.conn)
        .await
        .map_err(sqlx_error)?
        .into_iter()
        .collect();
        Ok(CardMaps {
            base,
            local,
            remote,
        })
    }

    async fn apply_note_grave(&mut self, note_id: NoteId) -> Result<(), Error> {
        match read_usn(self.conn, SyncKind::Note, note_id.packed()).await? {
            None => Ok(()),
            Some(-1) => {
                // Edited here, deleted there: the edit wins. The server deleted the note's cards
                // and unlinked its reviews, so all of them are sent back.
                let base =
                    read_base::<NoteRecord>(self.conn, SyncKind::Note, note_id.packed()).await?;
                let local = read_note(self.conn, note_id).await?;
                self.record_conflict(note_id, base.as_ref(), local.as_ref(), None)
                    .await?;
                let card_ids: Vec<i64> =
                    sqlx::query_scalar("SELECT id FROM card WHERE note_id = ?")
                        .bind(note_id)
                        .fetch_all(&mut *self.conn)
                        .await
                        .map_err(sqlx_error)?;
                mark_dirty(self.conn, SyncKind::Card, &card_ids).await?;
                sqlx::query(
                    "UPDATE review_log SET usn = -1
                     WHERE card_id IN (SELECT id FROM card WHERE note_id = ?)",
                )
                .bind(note_id)
                .execute(&mut *self.conn)
                .await
                .map_err(sqlx_error)?;
                Ok(())
            }
            Some(_) => {
                delete_row(self.conn, SyncKind::Note, note_id.packed()).await?;
                self.outcome.applied.notes_deleted.insert(note_id);
                Ok(())
            }
        }
    }

    async fn merge_note(&mut self, remote: &NoteRecord) -> Result<(), Error> {
        let Some(local) = read_note(self.conn, remote.id).await? else {
            if has_grave(self.conn, SyncKind::Note, remote.id.packed()).await? {
                // Deleted here, edited there: the edit wins.
                remove_grave(self.conn, Grave::note(remote.id)).await?;
                self.resurrected.insert(remote.id);
                upsert_note(self.conn, remote, self.usn, true).await?;
                self.record_conflict(remote.id, None, None, Some(remote))
                    .await?;
            } else {
                upsert_note(self.conn, remote, self.usn, true).await?;
            }
            self.outcome.applied.notes_changed.insert(remote.id);
            return Ok(());
        };
        if !self.is_dirty(SyncKind::Note, remote.id.packed()).await? {
            if local != *remote {
                upsert_note(self.conn, remote, self.usn, local.data != remote.data).await?;
                self.outcome.applied.notes_changed.insert(remote.id);
            }
            return Ok(());
        }
        let base = read_base::<NoteRecord>(self.conn, SyncKind::Note, remote.id.packed())
            .await?
            // A row that is new on both sides is one this side already pushed, before a sync
            // that did not finish. The local version is the newer one.
            .unwrap_or_else(|| remote.clone());
        let tokens = self.tokenize(remote.id, &base, &local, remote).await?;
        let mut text = match &tokens {
            Some((b, l, r)) => match merge_text(b, l, r) {
                // The sides name different cards in the same place (each replaced a card), but
                // their texts may still merge, matching cards by position. Also when both made
                // the same edit, as when each added the same cloze without its order and gave it
                // a card of its own.
                TextMerge::Conflict => match merge_text(&base.data, &local.data, &remote.data) {
                    TextMerge::Merged(merged) => TextMerge::Merged(merged),
                    _ if local.data == remote.data => TextMerge::Merged(local.data.clone()),
                    _ => TextMerge::Conflict,
                },
                text => text,
            },
            None => merge_text(&base.data, &local.data, &remote.data),
        };
        if let TextMerge::Merged(ref merged) = text
            && !self.parses(local.parser_id, merged).await?
        {
            text = TextMerge::Conflict;
        }
        // The text of a note whose cards are reconciled is written by `reconcile_cards`.
        let data = match &text {
            TextMerge::Unchanged(Side::Remote) => remote.data.clone(),
            _ => local.data.clone(),
        };
        let merged = NoteRecord {
            id: remote.id,
            data,
            created_at: merge3_or(
                &base.created_at,
                &local.created_at,
                &remote.created_at,
                Side::Local,
            ),
            updated_at: local.updated_at.max(remote.updated_at),
            custom_data: merge_json(
                &base.custom_data,
                &local.custom_data,
                &remote.custom_data,
                Side::Local,
            )
            .0,
            parser_id: merge3_or(
                &base.parser_id,
                &local.parser_id,
                &remote.parser_id,
                Side::Local,
            ),
            tags: merge_sets(&base.tags, &local.tags, &remote.tags),
            keywords: merge_sets(&base.keywords, &local.keywords, &remote.keywords),
        };
        let usn = self.usn_for(&merged, remote);
        upsert_note(self.conn, &merged, usn, merged.data != local.data).await?;
        if merged != local {
            self.outcome.applied.notes_changed.insert(remote.id);
        }
        match text {
            TextMerge::Merged(merged_text) => {
                self.reconcile.insert(remote.id, merged_text);
            }
            TextMerge::Conflict => {
                let local_text = tokens.map_or_else(|| local.data.clone(), |(_, l, _)| l);
                self.reconcile.insert(remote.id, local_text);
                self.record_conflict(remote.id, Some(&base), Some(&local), Some(remote))
                    .await?;
            }
            TextMerge::Unchanged(_) => {}
        }
        Ok(())
    }

    /// Whether `text` (with card ids for orders, see [`orders`]) gives cards, so a merged text
    /// that no longer parses becomes a conflict instead of failing the sync.
    async fn parses(&mut self, parser_id: i64, text: &str) -> Result<bool, Error> {
        let parser = parser_of(self.conn, parser_id).await?;
        let Ok((text, _)) = orders::from_card_ids(parser.as_ref(), text) else {
            return Ok(false);
        };
        let config = read_external_config().ok();
        Ok(add_order_to_note_data(
            parser.as_ref(),
            &text,
            config.as_ref().map(|c| &c.overlapper),
        )
        .is_ok())
    }

    /// The base, local and remote text of a note with each side's card orders replaced by the
    /// ids of the cards they name on that side (see [`orders`]). `None` if the sides use
    /// different parsers, or a text does not parse.
    async fn tokenize(
        &mut self,
        note_id: NoteId,
        base: &NoteRecord,
        local: &NoteRecord,
        remote: &NoteRecord,
    ) -> Result<Option<(String, String, String)>, Error> {
        if base.parser_id != local.parser_id || local.parser_id != remote.parser_id {
            return Ok(None);
        }
        let parser = parser_of(self.conn, local.parser_id).await?;
        let maps = self.card_maps(note_id).await?;
        let tokenize = |text: &str, cards: &HashMap<u32, CardId>| {
            orders::to_card_ids(parser.as_ref(), text, cards).ok()
        };
        Ok((|| {
            Some((
                tokenize(&base.data, &maps.base)?,
                tokenize(&local.data, &maps.local)?,
                tokenize(&remote.data, &maps.remote)?,
            ))
        })())
    }

    async fn merge_card(&mut self, remote: &CardRecord) -> Result<(), Error> {
        let Some(local) = read_card(self.conn, remote.id).await? else {
            let card_grave = Grave {
                kind: SyncKind::Card,
                oid: remote.id,
            };
            if has_grave(self.conn, SyncKind::Card, remote.id).await? {
                // A card deleted here (its cloze was removed) stays deleted, unless its whole note
                // comes back.
                if !self.resurrected.contains(&remote.note_id) {
                    return Ok(());
                }
                remove_grave(self.conn, card_grave).await?;
            }
            if upsert_card(self.conn, remote, self.usn).await? {
                self.outcome.applied.notes_changed.insert(remote.note_id);
            }
            return Ok(());
        };
        if !self.is_dirty(SyncKind::Card, remote.id).await? {
            if !cards_equal(&local, remote) {
                upsert_card(self.conn, remote, self.usn).await?;
                self.outcome.applied.notes_changed.insert(remote.note_id);
            }
            return Ok(());
        }
        let base = read_base::<CardRecord>(self.conn, SyncKind::Card, remote.id)
            .await?
            .unwrap_or_else(|| remote.clone());
        // Crams are left out on both sides: they did not change the card's scheduling, so a cram
        // on one side must not make its scheduling win over a review on the other.
        let local_latest: Option<i64> = sqlx::query_scalar(
            "SELECT MAX(reviewed_at) FROM review_log WHERE card_id = ? AND usn = -1 AND kind < ?",
        )
        .bind(remote.id)
        .bind(ReviewLogKind::FIRST_UNREPLAYED)
        .fetch_one(&mut *self.conn)
        .await
        .map_err(sqlx_error)?;
        let remote_latest = self
            .pulled
            .review_logs
            .iter()
            .filter(|log| {
                log.card_id == Some(remote.id)
                    && log.kind < i64::from(ReviewLogKind::FIRST_UNREPLAYED)
            })
            .map(|log| log.reviewed_at)
            .max();
        let (merged, replay) = merge_card(&base, &local, remote, local_latest, remote_latest);
        if replay {
            self.replay.insert(remote.id);
        }
        let usn = if cards_equal(&merged, remote) {
            self.usn
        } else {
            -1
        };
        upsert_card(self.conn, &merged, usn).await?;
        if !cards_equal(&merged, &local) {
            self.outcome.applied.notes_changed.insert(remote.note_id);
        }
        Ok(())
    }

    /// Recomputes the memory state of cards both sides reviewed, from all their reviews.
    async fn replay_cards(&mut self) -> Result<(), Error> {
        let config = read_external_config().unwrap_or_default();
        for card_id in std::mem::take(&mut self.replay) {
            let logs = fetch_review_logs_for_replay(&mut *self.conn, card_id).await?;
            if logs.is_empty() {
                continue;
            }
            let scheduler_name = logs.iter().rev().find(|log| log.is_review()).map_or_else(
                || get_default_scheduler_name().to_string(),
                |log| log.scheduler_name.clone(),
            );
            let scheduler = get_scheduler_from_string(&scheduler_name)?;
            let card: Card = sqlx::query_as("SELECT * FROM card WHERE id = ?")
                .bind(card_id)
                .fetch_one(&mut *self.conn)
                .await
                .map_err(sqlx_error)?;
            // With the steps of the card's preset
            let configs = CardConfigs::load(&mut *self.conn, &config, Some(&[card_id])).await?;
            let replayed = scheduler.compute_memory_state(
                configs.get(card_id),
                logs,
                card.desired_retention,
            )?;
            sqlx::query(
                "UPDATE card SET stability = ?, stability_fast = ?, difficulty = ?, state = ?, due = ?,
                 usn = -1
                 WHERE id = ?",
            )
            .bind(replayed.stability)
            .bind(replayed.stability_fast)
            .bind(replayed.difficulty)
            .bind(replayed.state)
            .bind(replayed.due.timestamp())
            .bind(card_id)
            .execute(&mut *self.conn)
            .await
            .map_err(sqlx_error)?;
        }
        Ok(())
    }

    async fn apply_card_grave(&mut self, card_id: CardId) -> Result<(), Error> {
        let note_id: Option<NoteId> = sqlx::query_scalar("SELECT note_id FROM card WHERE id = ?")
            .bind(card_id)
            .fetch_optional(&mut *self.conn)
            .await
            .map_err(sqlx_error)?;
        let Some(note_id) = note_id else {
            return Ok(());
        };
        // The cards of a note whose text both sides changed follow the merged text.
        if self.reconcile.contains_key(&note_id) {
            return Ok(());
        }
        delete_row(self.conn, SyncKind::Card, card_id).await?;
        self.outcome.applied.notes_changed.insert(note_id);
        Ok(())
    }

    async fn apply_tag_grave(&mut self, tag_id: TagId) -> Result<(), Error> {
        let Some(usn) = read_usn(self.conn, SyncKind::Tag, tag_id).await? else {
            return Ok(());
        };
        let note_ids: Vec<i64> =
            sqlx::query_scalar("SELECT note_id FROM note_tag WHERE tag_id = ?")
                .bind(tag_id)
                .fetch_all(&mut *self.conn)
                .await
                .map_err(sqlx_error)?;
        self.outcome
            .applied
            .notes_changed
            .extend(note_ids.iter().copied().map(NoteId::from_packed));
        if usn == -1 {
            // Changed here: keep the tag, and send back what it is on, which the server dropped
            // with it.
            mark_dirty(self.conn, SyncKind::Note, &note_ids).await?;
            let card_ids: Vec<i64> =
                sqlx::query_scalar("SELECT card_id FROM card_tag WHERE tag_id = ?")
                    .bind(tag_id)
                    .fetch_all(&mut *self.conn)
                    .await
                    .map_err(sqlx_error)?;
            mark_dirty(self.conn, SyncKind::Card, &card_ids).await?;
            return Ok(());
        }
        delete_row(self.conn, SyncKind::Tag, tag_id).await
    }

    async fn apply_parser_grave(&mut self, parser_id: i64) -> Result<(), Error> {
        let Some(usn) = read_usn(self.conn, SyncKind::Parser, parser_id).await? else {
            return Ok(());
        };
        let used: Option<i64> =
            sqlx::query_scalar("SELECT 1 FROM note WHERE parser_id = ? LIMIT 1")
                .bind(parser_id)
                .fetch_optional(&mut *self.conn)
                .await
                .map_err(sqlx_error)?;
        if usn == -1 || used.is_some() {
            // Notes here still use it, so the server gets it back.
            mark_dirty(self.conn, SyncKind::Parser, &[parser_id]).await?;
            return Ok(());
        }
        delete_row(self.conn, SyncKind::Parser, parser_id).await
    }
}

fn scheduling_equal(a: &CardRecord, b: &CardRecord) -> bool {
    a.due == b.due
        && a.state == b.state
        && f64_eq(a.stability, b.stability)
        && f64_eq(a.stability_fast, b.stability_fast)
        && f64_eq(a.difficulty, b.difficulty)
}

/// Cards compare with a tolerance on their floats, which round-trip through JSON snapshots.
pub(crate) fn cards_equal(a: &CardRecord, b: &CardRecord) -> bool {
    scheduling_equal(a, b)
        && f64_eq(a.desired_retention, b.desired_retention)
        && a.id == b.id
        && a.note_id == b.note_id
        && a.order == b.order
        && a.back_type == b.back_type
        && a.created_at == b.created_at
        && a.special_state == b.special_state
        && a.flag == b.flag
        && a.custom_data == b.custom_data
        && a.tags == b.tags
}

/// Merges a card changed on both sides. Its scheduling (due, stability, `stability_fast`, difficulty, state) is
/// taken as a whole from one side: the one that changed it, or if both did, the one with the
/// newer review (else the newer change). If both reviewed it, the returned flag asks for the
/// memory state to be replayed from both sides' reviews.
pub(crate) fn merge_card(
    base: &CardRecord,
    local: &CardRecord,
    remote: &CardRecord,
    local_latest_review: Option<i64>,
    remote_latest_review: Option<i64>,
) -> (CardRecord, bool) {
    let newer = if remote.updated_at > local.updated_at {
        Side::Remote
    } else {
        Side::Local
    };
    let local_changed = !scheduling_equal(base, local);
    let remote_changed = !scheduling_equal(base, remote);
    let scheduling_side = if !remote_changed {
        Side::Local
    } else if !local_changed {
        Side::Remote
    } else {
        match (local_latest_review, remote_latest_review) {
            (Some(l), Some(r)) if r > l => Side::Remote,
            (Some(_), _) => Side::Local,
            (None, Some(_)) => Side::Remote,
            (None, None) => newer,
        }
    };
    let replay = local_changed
        && remote_changed
        && local_latest_review.is_some()
        && remote_latest_review.is_some();
    let scheduling = match scheduling_side {
        Side::Local => local,
        Side::Remote => remote,
    };
    let desired_retention = if f64_eq(local.desired_retention, remote.desired_retention)
        || f64_eq(remote.desired_retention, base.desired_retention)
    {
        local.desired_retention
    } else if f64_eq(local.desired_retention, base.desired_retention) {
        remote.desired_retention
    } else {
        match newer {
            Side::Local => local.desired_retention,
            Side::Remote => remote.desired_retention,
        }
    };
    let merged = CardRecord {
        id: local.id,
        note_id: merge3_or(&base.note_id, &local.note_id, &remote.note_id, Side::Local),
        order: merge3_or(&base.order, &local.order, &remote.order, Side::Local),
        back_type: merge3_or(
            &base.back_type,
            &local.back_type,
            &remote.back_type,
            Side::Local,
        ),
        created_at: local.created_at,
        updated_at: local.updated_at.max(remote.updated_at),
        due: scheduling.due,
        stability: scheduling.stability,
        stability_fast: scheduling.stability_fast,
        difficulty: scheduling.difficulty,
        desired_retention,
        special_state: merge3_or(
            &base.special_state,
            &local.special_state,
            &remote.special_state,
            newer,
        ),
        state: scheduling.state,
        flag: merge3_or(&base.flag, &local.flag, &remote.flag, newer),
        custom_data: merge_json(
            &base.custom_data,
            &local.custom_data,
            &remote.custom_data,
            newer,
        )
        .0,
        tags: merge_sets(&base.tags, &local.tags, &remote.tags),
    };
    (merged, replay)
}

/// Gives a note whose text both sides changed the cards its final `text` asks for, keeping the
/// card each cloze already has on either side: the card the text names (`text` has card ids for
/// orders, see [`orders`]), else the one with the cloze's uid, else (when the text names no cards
/// at all) the one in its place. Cards nothing asks for are deleted. Writes the text with its card
/// orders renumbered. What it changes is a local change, so the server gets the result. What it
/// leaves as it was stays as the merge left it.
#[expect(clippy::too_many_lines)]
pub(crate) async fn reconcile_cards(
    conn: &mut SqliteConnection,
    note_id: NoteId,
    text: &str,
    now: DateTime<Utc>,
) -> Result<(), Error> {
    let parser_id: i64 = sqlx::query_scalar("SELECT parser_id FROM note WHERE id = ?")
        .bind(note_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(sqlx_error)?;
    let parser = parser_of(conn, parser_id).await?;
    let config = read_external_config().ok();
    let (text, numbered_cards) = orders::from_card_ids(parser.as_ref(), text)?;
    let (text, card_datas) = add_order_to_note_data(
        parser.as_ref(),
        &text,
        config.as_ref().map(|c| &c.overlapper),
    )?;

    let cards: Vec<Card> =
        sqlx::query_as(r#"SELECT * FROM card WHERE note_id = ? ORDER BY "order", id"#)
            .bind(note_id)
            .fetch_all(&mut *conn)
            .await
            .map_err(sqlx_error)?;
    let uid_of = |card: &Card| {
        card.custom_data
            .get("cloze_uid")
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let wanted_uids: BTreeSet<String> = card_datas
        .iter()
        .filter_map(|c| c.cloze_uid.map(|u| u.to_string()))
        .collect();
    let mut by_uid: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, card) in cards.iter().enumerate() {
        if let Some(uid) = uid_of(card) {
            by_uid.entry(uid).or_default().push(i);
        }
    }
    let mut used = vec![false; cards.len()];
    let mut to_create = Vec::new();
    let index_of: HashMap<CardId, usize> = cards
        .iter()
        .enumerate()
        .map(|(j, card)| (card.id, j))
        .collect();
    for (i, card_data) in card_datas.iter().enumerate() {
        let order = (i + 1) as u32;
        // The card the text names, if it still exists.
        let named = card_data
            .previous_order
            .and_then(|previous| numbered_cards.get(&previous))
            .and_then(|id| index_of.get(id).copied())
            .filter(|&j| !used[j]);
        let by_uid_match = || {
            card_data.cloze_uid.and_then(|uid| {
                by_uid
                    .get(&uid.to_string())
                    .and_then(|candidates| candidates.iter().copied().find(|&j| !used[j]))
            })
        };
        // Positional fallback, when the text names no cards at all: a card in the same place
        // whose own cloze is not asked for by uid elsewhere.
        let by_position = || {
            if !numbered_cards.is_empty() {
                return None;
            }
            cards.iter().enumerate().position(|(j, card)| {
                !used[j]
                    && card.order == order
                    && uid_of(card).is_none_or(|uid| !wanted_uids.contains(&uid))
            })
        };
        let picked = named.or_else(by_uid_match).or_else(by_position);
        let Some(j) = picked else {
            let mut card = Card::new(now);
            card.note_id = note_id;
            card.order = order;
            card.back_type = card_data.back_type;
            if card_data.is_suspended == Some(true) {
                card.special_state = Some(SpecialState::Suspended);
            }
            if let (Some(uid), Value::Object(map)) = (card_data.cloze_uid, &mut card.custom_data) {
                map.insert("cloze_uid".to_string(), Value::String(uid.to_string()));
            }
            to_create.push(card);
            continue;
        };
        used[j] = true;
        let card = &cards[j];
        let mut special_state = card.special_state;
        match card_data.is_suspended {
            Some(true) => special_state = Some(SpecialState::Suspended),
            Some(false) if special_state == Some(SpecialState::Suspended) => special_state = None,
            _ => {}
        }
        let mut custom_data = card.custom_data.clone();
        if let Value::Object(ref mut map) = custom_data {
            match card_data.cloze_uid {
                Some(uid) => {
                    map.insert("cloze_uid".to_string(), Value::String(uid.to_string()));
                }
                None => {
                    map.remove("cloze_uid");
                }
            }
        }
        // Already as the merge left it, dirty only if it differs from the server's. Marked dirty
        // regardless, a note received from the server could be pushed back, and a delete there
        // then taken for an edit here.
        if card.order == order
            && card.back_type == card_data.back_type
            && card.special_state == special_state
            && card.custom_data == custom_data
        {
            continue;
        }
        mark_dirty(conn, SyncKind::Card, &[card.id]).await?;
        sqlx::query(
            r#"UPDATE card SET "order" = ?, back_type = ?, special_state = ?, custom_data = ?,
               updated_at = ? WHERE id = ?"#,
        )
        .bind(order)
        .bind(card_data.back_type)
        .bind(special_state)
        .bind(&custom_data)
        .bind(now.timestamp())
        .bind(card.id)
        .execute(&mut *conn)
        .await
        .map_err(sqlx_error)?;
    }
    for (card, used) in cards.iter().zip(&used) {
        if !used {
            delete_row(conn, SyncKind::Card, card.id).await?;
            insert_grave(
                conn,
                Grave {
                    kind: SyncKind::Card,
                    oid: card.id,
                },
                -1,
            )
            .await?;
        }
    }
    create_cards_on(&mut *conn, &to_create).await?;

    // Likewise the note
    let current: Option<String> = sqlx::query_scalar("SELECT data FROM note WHERE id = ?")
        .bind(note_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(sqlx_error)?;
    if current.is_none_or(|current| current == text) {
        return Ok(());
    }
    mark_dirty(conn, SyncKind::Note, &[note_id.packed()]).await?;
    sqlx::query("UPDATE note SET data = ? WHERE id = ?")
        .bind(&text)
        .bind(note_id)
        .execute(&mut *conn)
        .await
        .map_err(sqlx_error)?;
    // The renumbered orders can change embedded keywords' or links' positions only, but rebuild
    // them like any other text change.
    let record = read_note(conn, note_id).await?.expect("note exists");
    upsert_note(conn, &record, -1, true).await?;
    Ok(())
}
