//! # Undo Functionality
//!
//! ## Outline
//! - To undo an event, you append a new event to the event log that reverses the previous event. For example, to undo `AddNote`, you append a `DeleteNote` event.
//!
//! ## Problems and Solutions
//! - Syncing between replicas
//!   - Events stay on the replica that recorded them. An undo is a change like any other, which
//!     the next sync sends, so an event can be undone after a sync too, unless the sync changed
//!     the same notes, cards, tags or parsers since ([`received`]).
//! - Branching undo logs
//!   - Events can be undone by their id, so the user can submit the exact action they want to undo.
//!   - If the user does `create parser -> add note to parser -> UNDO: create parser`, then throw error saying cannot delete parser since notes depend on it.
//! - Importing a bunch of notes at once. This should all be undone at once.
//!   - `group_id` field, so all those actions will be undone at once
//! - Redo
//!   - Every undo records the event it reverses in `reverts_event_id`. Redoing an undo reverses it
//!     the same way, so a redo is an event that reverts an undo. The `event_action` view derives
//!     whether an event is an action, an undo or a redo from that chain.

use std::collections::BTreeSet;

use chrono::Utc;
use serde::de::DeserializeOwned;
use sqlx::AssertSqlSafe;
use sqlx::SqlitePool;

/// Deserializes `event.payload` into `T`, returning an error instead of panicking if the stored
/// JSON does not match the expected schema.
pub(super) fn parse_payload<T: DeserializeOwned>(event: &Event) -> Result<T, Error> {
    serde_json::from_value(event.payload.clone()).map_err(|e| {
        Error::Library(LibraryError::InvalidConfig(format!(
            "Event {} ({:?}) has an unreadable payload: {e}",
            event.id, event.kind
        )))
    })
}

use crate::Error;
use crate::LibraryError;
use crate::api::review::leave_filtered_tag;
use crate::api::review::rejoin_filtered_tag;
use crate::api::undo::invert_payload::create_undo_event;
use crate::api::undo::payloads::CreateNotesPayload;
use crate::api::undo::payloads::CreateParserPayload;
use crate::api::undo::payloads::CreateTagPayload;
use crate::api::undo::payloads::DeleteNotesPayload;
use crate::api::undo::payloads::DeleteParserPayload;
use crate::api::undo::payloads::DeleteTagPayload;
use crate::api::undo::payloads::ForgetCardPayload;
use crate::api::undo::payloads::OptimizeSchedulerPayload;
use crate::api::undo::payloads::RateCardPayload;
use crate::api::undo::payloads::RelocateCardsPayload;
use crate::api::undo::payloads::UnmoveCardsPayload;
use crate::api::undo::payloads::UnreviewPayload;
use crate::api::undo::payloads::UpdateCardPayload;
use crate::api::undo::payloads::UpdateCardTagsPayload;
use crate::api::undo::payloads::UpdateNotesPayload;
use crate::api::undo::payloads::UpdateParserPayload;
use crate::api::undo::payloads::UpdateSettingsPayload;
use crate::api::undo::payloads::UpdateTagPayload;
use crate::model::Event;
use crate::model::EventAction;
use crate::model::EventType;
use crate::model::NoteId;
use crate::notes_vcs;
use crate::schema::undo::EventEntry;
use crate::schema::undo::EventSummary;
use crate::schema::undo::GroupEventsRequest;
use crate::schema::undo::ListEventsRequest;
use crate::schema::undo::RedoEventRequest;
use crate::schema::undo::RedoEventResponse;
use crate::schema::undo::UndoEventRequest;
use crate::schema::undo::UndoEventResponse;

mod describe;
mod event_actions;
mod invert_payload;
mod received;
pub use event_actions::create_event_group;
pub(crate) use event_actions::create_event_group_on;
pub use event_actions::insert_events;
pub(crate) use event_actions::insert_events_on;
pub(crate) use event_actions::join_event_group;
pub(crate) mod payloads;

#[cfg(test)]
mod e2e_tests;

/// A number that grows whenever notes change: the newest note event id, plus an offset that each
/// sync changing notes moves on (see [`crate::sync::NOTES_VERSION_OFFSET_KEY`]). For noticing
/// changes, not for passing to undo.
pub async fn get_latest_note_event_id(db: &SqlitePool) -> Result<i64, Error> {
    let id: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(id), 0)
             + COALESCE((SELECT CAST(value AS INTEGER) FROM app_state WHERE key = ?), 0)
         FROM event WHERE kind IN (?, ?, ?)",
    )
    .bind(crate::sync::NOTES_VERSION_OFFSET_KEY)
    .bind(EventType::CreateNotes)
    .bind(EventType::UpdateNotes)
    .bind(EventType::DeleteNotes)
    .fetch_one(db)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;
    Ok(id)
}

/// SQL condition that event `e` has not been reverted, i.e. undone (or, for an undo, redone).
const NOT_REVERTED: &str = "NOT EXISTS (SELECT 1 FROM event r WHERE r.reverts_event_id = e.id)";

/// [`EventType::AUTOMATIC`] as a list for `IN (…)`
fn automatic_kinds_sql() -> String {
    EventType::AUTOMATIC
        .iter()
        .map(|kind| (*kind as u8).to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

async fn fetch_event(db: &SqlitePool, id: i64) -> Result<Option<Event>, Error> {
    sqlx::query_as(r"SELECT * FROM event WHERE id = ?")
        .bind(id)
        .fetch_optional(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })
}

async fn event_action(db: &SqlitePool, id: i64) -> Result<EventAction, Error> {
    sqlx::query_scalar(r"SELECT action FROM event_action WHERE id = ?")
        .bind(id)
        .fetch_one(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })
}

pub(crate) async fn is_reverted(db: &SqlitePool, id: i64) -> Result<bool, Error> {
    sqlx::query_scalar(r"SELECT EXISTS (SELECT 1 FROM event WHERE reverts_event_id = ?)")
        .bind(id)
        .fetch_one(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })
}

/// `event`, or with `whole_group`, every event in its group that has not been reverted yet.
async fn expand_group(
    db: &SqlitePool,
    event: Event,
    whole_group: bool,
) -> Result<Vec<Event>, Error> {
    let Some(group_id) = event.group_id.filter(|_| whole_group) else {
        return Ok(vec![event]);
    };
    sqlx::query_as(AssertSqlSafe(format!(
        "SELECT e.* FROM event e WHERE e.group_id = ? AND {NOT_REVERTED} ORDER BY e.id ASC"
    )))
    .bind(group_id)
    .fetch_all(db)
    .await
    .map_err(|e| Error::Sqlx { source: e })
}

/// Errors unless `event` can be reverted by an undo (`redo == false`), which takes an action or a
/// redo, or by a redo, which takes an undo. Either way it must not have been reverted already.
async fn check_revertible(db: &SqlitePool, event: &Event, redo: bool) -> Result<(), Error> {
    let is_undo = event_action(db, event.id).await? == EventAction::Undo;
    if is_undo != redo {
        let msg = if redo {
            format!(
                "Event {} is not an undo, so there is nothing to redo",
                event.id
            )
        } else {
            format!("Event {} is an undo. Use redo to reverse it", event.id)
        };
        return Err(Error::Library(LibraryError::InvalidConfig(msg)));
    }
    if is_reverted(db, event.id).await? {
        let verb = if redo { "redone" } else { "undone" };
        return Err(Error::Library(LibraryError::InvalidConfig(format!(
            "Event {} has already been {verb}",
            event.id
        ))));
    }
    Ok(())
}

/// Undoes an action, or redoes an undo, by appending and applying the events that reverse
/// `events`. Returns the ids of the new events, oldest first.
///
/// When reversing several events, the new events form their own group (rather than joining the
/// group of `events`), so that the whole undo can be redone at once.
async fn revert_events(db: &SqlitePool, events: &[Event]) -> Result<Vec<i64>, Error> {
    let at = Utc::now();
    let mut group_id = None;
    let mut new_event_ids = Vec::with_capacity(events.len());
    // Reverse each event in reverse chronological order, validating dependencies just before each
    // application. Validating inline (rather than upfront) ensures that when reversing a group,
    // earlier reversals in the same batch have already cleaned up their associations before the
    // later events are validated.
    for event in events.iter().rev() {
        validate_undo_dependencies(db, event).await?;
        let mut new_event = create_undo_event(db, event, at, group_id).await?;
        if events.len() > 1 && group_id.is_none() {
            // Same convention as `create_event_group`: the group id is the first event's id
            sqlx::query(r"UPDATE event SET group_id = ? WHERE id = ?")
                .bind(new_event.id)
                .bind(new_event.id)
                .execute(db)
                .await
                .map_err(|e| Error::Sqlx { source: e })?;
            group_id = Some(new_event.id);
            new_event.group_id = group_id;
        }
        Box::pin(apply_event(db, &new_event)).await?;
        new_event_ids.push(new_event.id);
    }
    Ok(new_event_ids)
}

/// Describes `events` before they are reverted, since reverting can delete what describes them.
async fn summarize_all(db: &SqlitePool, events: &[Event]) -> Result<Vec<EventSummary>, Error> {
    let mut summaries = Vec::with_capacity(events.len());
    for event in events {
        summaries.push(describe::summarize(db, event).await?);
    }
    Ok(summaries)
}

/// Puts `body.event_ids`, with the groups they lead, in one group led by the oldest, so undoing
/// the group reverts them all.
///
/// Each must be an action that has not been undone, and lead its group if it is in one: taking an
/// event out of the middle of a group would leave the rest to be undone without it.
pub async fn group_events(db: &SqlitePool, body: GroupEventsRequest) -> Result<(), Error> {
    let mut event_ids = body.event_ids;
    event_ids.sort_unstable();
    event_ids.dedup();
    let Some((&leader, others)) = event_ids.split_first() else {
        return Ok(());
    };
    let mut events = Vec::with_capacity(event_ids.len());
    for &id in &event_ids {
        let Some(event) = fetch_event(db, id).await? else {
            return Err(Error::Library(LibraryError::InvalidConfig(format!(
                "Event {id} does not exist"
            ))));
        };
        if event_action(db, id).await? != EventAction::Do || is_reverted(db, id).await? {
            return Err(Error::Library(LibraryError::InvalidConfig(format!(
                "Event {id} is not an action that can still be undone, so it cannot be grouped"
            ))));
        }
        if event.group_id.is_some_and(|group_id| group_id != id) {
            return Err(Error::Library(LibraryError::InvalidConfig(format!(
                "Event {id} is part of the group of event {}, so it cannot be grouped alone",
                event.group_id.unwrap()
            ))));
        }
        events.push(event);
    }
    for &other in others {
        join_event_group(db, leader, other).await?;
    }
    Ok(())
}

/// The kinds of events that add, edit or delete notes, which describe a group best: an import's
/// group also creates the tags its notes name, and moves live notes' cards. An undo of them is one
/// of these kinds too.
const NOTE_KINDS: [EventType; 3] = [
    EventType::CreateNotes,
    EventType::UpdateNotes,
    EventType::DeleteNotes,
];

/// How the history describes `event`, an `action`, with the rest of its group if `group_size` is
/// more than 1: by the group's note events if it has any, such as an import's, else by `event`,
/// followed by how many other changes the group made.
async fn describe_entry(
    db: &SqlitePool,
    event: &Event,
    action: EventAction,
    group_size: i64,
) -> Result<String, Error> {
    if group_size <= 1 {
        return Ok(describe::summarize_as(db, event, action).await?.description);
    }
    let members: Vec<Event> = sqlx::query_as(r"SELECT * FROM event WHERE group_id = ? ORDER BY id")
        .bind(event.id)
        .fetch_all(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    let mut described = members
        .iter()
        .filter(|member| NOTE_KINDS.contains(&member.kind))
        .collect::<Vec<_>>();
    if described.is_empty() {
        described.push(event);
    }
    let mut parts = Vec::with_capacity(described.len());
    // A group's events are all actions, or all undos or redos of them
    for member in &described {
        parts.push(
            describe::summarize_as(db, member, action)
                .await?
                .description,
        );
    }
    let description = parts.join("; ");
    let others = group_size - i64::try_from(described.len()).unwrap_or(i64::MAX);
    if others <= 0 {
        return Ok(description);
    }
    let plural = if others == 1 { "" } else { "s" };
    Ok(format!("{description} (and {others} more change{plural})"))
}

/// A page of the history of changes, newest first: each event, or each group as one entry, by its
/// first event, as undo and redo revert it. Ratings are left out unless `ratings`.
pub async fn list_events(
    db: &SqlitePool,
    request: ListEventsRequest,
) -> Result<Vec<EventEntry>, Error> {
    #[derive(sqlx::FromRow)]
    struct Row {
        #[sqlx(flatten)]
        event: Event,
        group_size: i64,
        reverted: bool,
    }
    let limit = request.limit.unwrap_or(30).clamp(1, 200);
    let ratings = [EventType::RateCard, EventType::UnrateCard]
        .iter()
        .map(|kind| (*kind as u8).to_string())
        .collect::<Vec<_>>()
        .join(", ");
    // A group's id is its first event's (see `create_event_group`). It is reverted once all of its
    // events are.
    let rows: Vec<Row> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT e.*,
             CASE WHEN e.group_id IS NULL THEN 1
                  ELSE (SELECT COUNT(*) FROM event g WHERE g.group_id = e.id) END AS group_size,
             NOT EXISTS (
                 SELECT 1 FROM event m
                 WHERE (m.id = e.id OR m.group_id = e.id)
                   AND NOT EXISTS (SELECT 1 FROM event r WHERE r.reverts_event_id = m.id)
             ) AS reverted
         FROM event e
         WHERE (e.group_id IS NULL OR e.group_id = e.id)
           AND (? IS NULL OR e.id < ?)
           AND (? OR e.kind NOT IN ({ratings}))
         ORDER BY e.id DESC LIMIT ?"
    )))
    .bind(request.before)
    .bind(request.before)
    .bind(request.ratings)
    .bind(limit)
    .fetch_all(db)
    .await
    .map_err(|e| Error::Sqlx { source: e })?;
    let mut entries = Vec::with_capacity(rows.len());
    for Row {
        event,
        group_size,
        reverted,
    } in rows
    {
        // An undo reverts an action or a redo, and a redo an undo, so the action alternates along
        // the chain of reverted events. Walked here rather than looked up in the `event_action`
        // view, which goes through every event.
        let mut depth = 0;
        let mut reverts = event.reverts_event_id;
        while let Some(id) = reverts {
            depth += 1;
            reverts = fetch_event(db, id).await?.and_then(|e| e.reverts_event_id);
        }
        let action = match depth {
            0 => EventAction::Do,
            d if d % 2 == 1 => EventAction::Undo,
            _ => EventAction::Redo,
        };
        let description = describe_entry(db, &event, action, group_size).await?;
        entries.push(EventEntry {
            id: event.id,
            kind: event.kind,
            action,
            created_at: event.created_at,
            description,
            group_size,
            reverted,
            automatic: event.kind.is_automatic(),
        });
    }
    Ok(entries)
}

/// Undoes `body.event_id`, or if `None`, the latest action or redo that has not been undone, other
/// than an [automatic](EventType::is_automatic) one.
pub async fn undo_event(
    db: &SqlitePool,
    body: UndoEventRequest,
) -> Result<Option<UndoEventResponse>, Error> {
    let event = if let Some(event_id) = body.event_id {
        let Some(event) = fetch_event(db, event_id).await? else {
            return Ok(None);
        };
        check_revertible(db, &event, false).await?;
        event
    } else {
        let event_opt: Option<Event> = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT e.* FROM event e JOIN event_action a ON a.id = e.id
             WHERE a.action != ? AND e.kind NOT IN ({}) AND {NOT_REVERTED}
             ORDER BY e.id DESC LIMIT 1",
            automatic_kinds_sql()
        )))
        .bind(EventAction::Undo)
        .fetch_optional(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
        let Some(event) = event_opt else {
            return Ok(None);
        };
        event
    };

    let events = expand_group(db, event, body.undo_group).await?;
    received::check_not_received(db, &events, received::Reverting::Undo).await?;
    let undone_events = summarize_all(db, &events).await?;
    let note_ids = affected_note_ids(db, &events).await?;
    let reverted = revert_events(db, &events).await;
    // Undo changes the database only, so the notes' files are regenerated from it, also if part
    // of the group was already reverted when an event failed.
    delete_files_of_deleted_notes_logged(db, &note_ids).await;
    notes_vcs::reconcile_after(db, note_ids, "undo").await;
    let undo_event_ids = reverted?;
    Ok(Some(UndoEventResponse {
        undone_events,
        undo_event_ids,
    }))
}

/// Redoes the undo `body.event_id`, or if `None`, the latest undo that has not been redone.
///
/// Like an editor, a new action clears what can be redone: with no id, an undo older than the
/// latest action is never picked, even if that action has since been undone too. An
/// [automatic](EventType::is_automatic) change, like the daily unbury, is not an action here.
pub async fn redo_event(
    db: &SqlitePool,
    body: RedoEventRequest,
) -> Result<Option<RedoEventResponse>, Error> {
    let event = if let Some(event_id) = body.event_id {
        let Some(event) = fetch_event(db, event_id).await? else {
            return Ok(None);
        };
        check_revertible(db, &event, true).await?;
        event
    } else {
        let event_opt: Option<Event> = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT e.* FROM event e JOIN event_action a ON a.id = e.id
             WHERE a.action = ? AND {NOT_REVERTED}
               AND NOT EXISTS (
                 SELECT 1 FROM event_action d JOIN event de ON de.id = d.id
                 WHERE d.action = ? AND d.id > e.id AND de.kind NOT IN ({})
               )
             ORDER BY e.id DESC LIMIT 1",
            automatic_kinds_sql()
        )))
        .bind(EventAction::Undo)
        .bind(EventAction::Do)
        .fetch_optional(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
        let Some(event) = event_opt else {
            return Ok(None);
        };
        event
    };

    let events = expand_group(db, event, body.redo_group).await?;
    received::check_not_received(db, &events, received::Reverting::Redo).await?;
    let redone_events = summarize_all(db, &events).await?;
    let note_ids = affected_note_ids(db, &events).await?;
    let reverted = revert_events(db, &events).await;
    delete_files_of_deleted_notes_logged(db, &note_ids).await;
    notes_vcs::reconcile_after(db, note_ids, "redo").await;
    let redo_event_ids = reverted?;
    Ok(Some(RedoEventResponse {
        redone_events,
        redo_event_ids,
    }))
}

/// Deletes the files of those of `note_ids` that reverting events deleted. The database has
/// changed, so a failure is logged rather than returned.
async fn delete_files_of_deleted_notes_logged(db: &SqlitePool, note_ids: &[NoteId]) {
    let note_ids = note_ids.iter().copied().collect();
    if let Err(e) =
        crate::api::note::stale_files::delete_files_of_deleted_notes(db, &note_ids).await
    {
        log::error!("Failed to delete the files of deleted notes: {e}");
    }
}

/// Notes whose files reverting `events` changes: notes they create, delete or update, and notes
/// with a tag they rename or delete, or with a parser they rename.
async fn affected_note_ids(db: &SqlitePool, events: &[Event]) -> Result<Vec<NoteId>, Error> {
    let mut ids: BTreeSet<NoteId> = BTreeSet::new();
    for event in events {
        let payload = &event.payload;
        if let Some(notes) = payload.get("notes").and_then(|n| n.as_array()) {
            ids.extend(
                notes
                    .iter()
                    .filter_map(|n| n.get("id")?.as_i64())
                    .map(NoteId::from_packed),
            );
        }
        if let Some(note_ids) = payload.get("note_ids").and_then(|n| n.as_array()) {
            ids.extend(
                note_ids
                    .iter()
                    .filter_map(serde_json::Value::as_i64)
                    .map(NoteId::from_packed),
            );
        }
        if event.kind == EventType::RelocateCards {
            let payload: RelocateCardsPayload = parse_payload(event)?;
            ids.extend(payload.note_ids());
        }
        if matches!(
            event.kind,
            EventType::UpdateTag | EventType::DeleteTag | EventType::CreateTag
        ) && let Some(id) = payload.get("id").and_then(|i| i.as_i64())
        {
            let rows: Vec<NoteId> = sqlx::query_scalar(
                r"SELECT note_id FROM note_tag WHERE tag_id = ?
                  UNION
                  SELECT c.note_id FROM card_tag ct JOIN card c ON c.id = ct.card_id WHERE ct.tag_id = ?",
            )
            .bind(id)
            .bind(id)
            .fetch_all(db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
            ids.extend(rows);
        } else if event.kind == EventType::UpdateParser
            && let Some(id) = payload.get("id").and_then(|i| i.as_i64())
        {
            let rows: Vec<NoteId> = sqlx::query_scalar(r"SELECT id FROM note WHERE parser_id = ?")
                .bind(id)
                .fetch_all(db)
                .await
                .map_err(|e| Error::Sqlx { source: e })?;
            ids.extend(rows);
        }
    }
    Ok(ids.into_iter().collect())
}

// Validates that undoing `event` won't violate referential integrity.
//
// Two cases require explicit checks; all others are either enforced by DB constraints or
// are safe by construction:
//
// - Undoing `CreateParser` deletes the parser. The DB RESTRICT FK prevents this when notes
//   still reference it, but we check early to surface a clear error message.
// - Undoing `DeleteParser` re-creates the parser. This is normally safe (RESTRICT means the
//   parser couldn't have been deleted while notes referenced it), but we guard against
//   inconsistent event-log state where the deletion was logged without actually succeeding.
//
// `DeleteTag` needs no check: after a real tag deletion `note_tag`/`card_tag` are already gone
// via CASCADE. Undoing `CreateTag` (which deletes the tag) is blocked if associations still exist,
// to prevent silently losing note/card tag data.
async fn validate_undo_dependencies(db: &SqlitePool, event: &Event) -> Result<(), Error> {
    match event.kind {
        EventType::CreateParser => {
            // Undoing CreateParser will delete the parser — block if notes still reference it.
            let payload: CreateParserPayload = parse_payload(event)?;
            if let Some(id) = payload.id {
                let note_count: i64 =
                    sqlx::query_scalar(r"SELECT COUNT(*) FROM note WHERE parser_id = ?")
                        .bind(id)
                        .fetch_one(db)
                        .await
                        .map_err(|e| Error::Sqlx { source: e })?;
                if note_count > 0 {
                    return Err(Error::Library(LibraryError::InvalidConfig(format!(
                        "Cannot undo CreateParser: {} notes still depend on parser '{}'",
                        note_count, payload.name
                    ))));
                }
            }
        }
        // A `CreateTag` that is the undo of a `DeleteTag` restored the associations that delete
        // removed, so redoing the delete removes them again, as the user originally asked.
        // `create_undo_payload` keeps them for another undo.
        EventType::CreateTag if event.reverts_event_id.is_none() => {
            // Undoing CreateTag will delete the tag (cascade-deleting note/card associations).
            // Block if any associations exist to prevent silent data loss.
            let payload: CreateTagPayload = parse_payload(event)?;
            if let Some(id) = payload.id {
                let note_tag_count: i64 =
                    sqlx::query_scalar(r"SELECT COUNT(*) FROM note_tag WHERE tag_id = ?")
                        .bind(id)
                        .fetch_one(db)
                        .await
                        .map_err(|e| Error::Sqlx { source: e })?;
                let card_tag_count: i64 =
                    sqlx::query_scalar(r"SELECT COUNT(*) FROM card_tag WHERE tag_id = ?")
                        .bind(id)
                        .fetch_one(db)
                        .await
                        .map_err(|e| Error::Sqlx { source: e })?;
                if note_tag_count > 0 || card_tag_count > 0 {
                    return Err(Error::Library(LibraryError::InvalidConfig(format!(
                        "Cannot undo CreateTag: {} note tags and {} card tags still reference tag '{}'",
                        note_tag_count, card_tag_count, payload.name
                    ))));
                }
            }
        }
        EventType::DeleteParser => {
            // Guard against inconsistent state where a DeleteParser event was logged but
            // notes still reference the parser id.
            let payload: DeleteParserPayload = parse_payload(event)?;
            let note_count: i64 =
                sqlx::query_scalar(r"SELECT COUNT(*) FROM note WHERE parser_id = ?")
                    .bind(payload.id)
                    .fetch_one(db)
                    .await
                    .map_err(|e| Error::Sqlx { source: e })?;
            if note_count > 0 {
                return Err(Error::Library(LibraryError::InvalidConfig(format!(
                    "Cannot undo DeleteParser: {} notes still depend on parser '{}'",
                    note_count, payload.name
                ))));
            }
        }
        _ => {}
    }
    Ok(())
}

#[expect(clippy::too_many_lines)]
async fn apply_event(db: &SqlitePool, event: &Event) -> Result<(), Error> {
    use crate::api::card::update_card_event;
    use crate::api::note::create_notes_event;
    use crate::api::note::delete_notes_event;
    use crate::api::note::update_notes_event;
    use crate::api::parser::create_parser_event;
    use crate::api::parser::delete_parser_event;
    use crate::api::parser::update_parser_event;
    use crate::api::tag::create_tag_event;
    use crate::api::tag::delete_tag_event;
    use crate::api::tag::update_tag_event;

    match event.kind {
        EventType::CreateParser => {
            let payload: CreateParserPayload = parse_payload(event)?;
            create_parser_event(db, payload, false).await?;
        }
        EventType::DeleteParser => {
            let payload: DeleteParserPayload = parse_payload(event)?;
            delete_parser_event(db, payload, false).await?;
        }
        EventType::UpdateParser => {
            let payload: UpdateParserPayload = parse_payload(event)?;
            let id = payload.id;
            // Undo payload already has .after = value to restore (create_undo_event swapped it)
            update_parser_event(db, payload, id, false).await?;
        }
        EventType::CreateTag => {
            let payload: CreateTagPayload = parse_payload(event)?;
            create_tag_event(db, payload, false).await?;
        }
        EventType::DeleteTag => {
            let payload: DeleteTagPayload = parse_payload(event)?;
            delete_tag_event(db, payload, false).await?;
        }
        EventType::UpdateTag => {
            let payload: UpdateTagPayload = parse_payload(event)?;
            let id = payload.id;
            // Undo payload already has .after = value to restore (create_undo_event swapped it)
            update_tag_event(db, payload, id, false).await?;
        }
        EventType::CreateNotes => {
            let payload: CreateNotesPayload = parse_payload(event)?;
            create_notes_event(db, payload, false).await?;
        }
        EventType::DeleteNotes => {
            let payload: DeleteNotesPayload = parse_payload(event)?;
            delete_notes_event(db, payload, false).await?;
        }
        EventType::RelocateCards => {
            let payload: RelocateCardsPayload = parse_payload(event)?;
            crate::api::note::relocate_cards_event(db, &payload).await?;
        }
        EventType::UpdateNotes => {
            let payload: UpdateNotesPayload = parse_payload(event)?;
            // Undo payload already has .after = value to restore (create_undo_event swapped it)
            update_notes_event(db, payload, false).await?;
        }
        EventType::UpdateCardTags => {
            let payload: UpdateCardTagsPayload = parse_payload(event)?;
            // Undo payload already has .after = value to restore (create_undo_event swapped it)
            crate::api::card_tags::update_card_tags_event(db, payload).await?;
        }
        EventType::OptimizeScheduler => {
            let payload: OptimizeSchedulerPayload = parse_payload(event)?;
            // The swapped payload's `after`, as for the card kinds
            let parameters = &payload.parameters.after;
            crate::config::write_fsrs_parameters(
                db,
                &parameters.fsrs_parameters,
                parameters.fitted,
            )
            .await?;
            update_card_event(db, payload.cards, false).await?;
        }
        EventType::UpdateSettings => {
            let payload: UpdateSettingsPayload = parse_payload(event)?;
            // The swapped payload's change, from `before` to `after`
            crate::settings::apply_change(db, &payload.text.before, &payload.text.after).await?;
        }
        // For every card kind, the payload already has .after = value to restore
        // (create_undo_event swapped it). Their `review_log` rows were handled while inverting.
        EventType::RateCard => {
            let payload: RateCardPayload = parse_payload(event)?;
            let card_id = payload.card.card_id;
            update_card_event(db, vec![payload.card], false).await?;
            update_card_event(db, payload.buried_siblings, false).await?;
            if let Some(left_tag) = payload.left_tag {
                leave_filtered_tag(db, card_id, left_tag.tag_id, left_tag.deleted_tag.is_some())
                    .await?;
            }
        }
        EventType::ForgetCard => {
            let payload: ForgetCardPayload = parse_payload(event)?;
            update_card_event(db, vec![payload.card], false).await?;
        }
        EventType::UnrateCard | EventType::UnforgetCard => {
            let payload: UnreviewPayload = parse_payload(event)?;
            let card_id = payload.card.card_id;
            update_card_event(db, vec![payload.card], false).await?;
            update_card_event(db, payload.buried_siblings, false).await?;
            if let Some(left_tag) = payload.left_tag {
                rejoin_filtered_tag(db, card_id, &left_tag).await?;
            }
        }
        EventType::UpdateCards
        | EventType::AdvanceCards
        | EventType::PostponeCards
        | EventType::SetCardsDue
        | EventType::ScheduleBreak
        | EventType::BuryCards
        | EventType::UnburyCards
        | EventType::DailyUnbury
        | EventType::RescheduleCards => {
            let payloads: Vec<UpdateCardPayload> = parse_payload(event)?;
            update_card_event(db, payloads, false).await?;
        }
        EventType::UnadvanceCards
        | EventType::UnpostponeCards
        | EventType::UnsetCardsDue
        | EventType::UnscheduleBreak => {
            let payload: UnmoveCardsPayload = parse_payload(event)?;
            update_card_event(db, payload.cards, false).await?;
        }
    }
    Ok(())
}
