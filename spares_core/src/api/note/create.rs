use std::collections::HashMap;

use chrono::DateTime;
use chrono::Utc;
use itertools::Itertools;
use serde_json::Value;
use sqlx::AssertSqlSafe;
use sqlx::sqlite::SqlitePool;

use super::BULK_REQUEST_THRESHOLD;
use crate::CardErrorKind;
use crate::Error;
use crate::LibraryError;
use crate::TagErrorKind;
use crate::api::MAX_ROWS_IN_QUERY;
use crate::api::card_tags;
use crate::api::execute_batched_query;
use crate::api::fetch_review_logs;
use crate::api::max_rows_for;
use crate::api::note::CardMove;
use crate::api::note::basic::fetch_note_snapshot;
use crate::api::note::check_card_moves;
use crate::api::note::move_cards;
use crate::api::parser::get_parser_name;
use crate::api::placeholders;
use crate::api::placeholders_2d;
use crate::api::tag::DEFAULT_TAG_AUTO_DELETE;
use crate::api::tag::create_tag;
use crate::api::tag::restore_tags;
use crate::api::undo::create_event_group;
use crate::api::undo::insert_events;
use crate::api::undo::join_event_group;
use crate::api::undo::payloads::CardLinks;
use crate::api::undo::payloads::CreateNotesPayload;
use crate::api::undo::payloads::CreateTagPayload;
use crate::api::undo::payloads::NoteSnapshot;
use crate::config::read_external_config;
use crate::config::read_internal_config;
use crate::config::write_internal_config;
use crate::helpers::remove_ancestor_tags;
use crate::ids::IdTable;
use crate::ids::allocate_note_ids;
use crate::ids::next_ids;
use crate::model::Card;
use crate::model::CardId;
use crate::model::EventType;
use crate::model::Note;
use crate::model::NoteId;
use crate::model::NoteLink;
use crate::model::SpecialState;
use crate::model::TagId;
use crate::notes_vcs;
use crate::parsers::CardInheritance;
use crate::parsers::InheritMode;
use crate::parsers::Parseable;
use crate::parsers::add_order_to_note_data;
use crate::parsers::extract_and_combine_keywords;
use crate::parsers::find_parser;
use crate::parsers::generate_files::GenerateNoteFilesRequest;
use crate::parsers::generate_files::GenerateNoteFilesRequests;
use crate::parsers::generate_files::create_note_files_bulk;
use crate::parsers::generate_files::generates_render_files;
use crate::schema::note::CreateNoteRequest;
use crate::schema::note::CreateNotesRequest;
use crate::schema::note::NoteResponse;
use crate::schema::note::NotesResponse;
use crate::schema::tag::CreateTagRequest;

pub async fn validate_tags(db: &SqlitePool, tags_by_note: Vec<&Vec<String>>) -> Result<(), Error> {
    let existing_filtered_tags_names: Vec<String> =
        sqlx::query_scalar(r"SELECT name FROM tag WHERE query IS NOT NULL")
            .fetch_all(db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
    for tags in tags_by_note {
        if let Some(filtered_tag) = tags
            .iter()
            .find(|t| existing_filtered_tags_names.contains(t))
        {
            return Err(Error::Library(LibraryError::Tag(
                TagErrorKind::InvalidInput(format!(
                    "Cannot create a note with a filtered tag `{}`. Filtered tags cannot be assigned to manually.",
                    filtered_tag
                )),
            )));
        }
    }
    Ok(())
}

pub async fn create_notes(
    db: &SqlitePool,
    body: CreateNotesRequest,
    at: DateTime<Utc>,
    all_parsers: &[fn() -> Box<dyn Parseable>],
    log: bool,
) -> Result<NotesResponse, Error> {
    Box::pin(create_notes_inner(db, body, at, all_parsers, log)).await
}

#[expect(clippy::too_many_lines)]
async fn create_notes_inner(
    db: &SqlitePool,
    body: CreateNotesRequest,
    at: DateTime<Utc>,
    all_parsers: &[fn() -> Box<dyn Parseable>],
    log: bool,
) -> Result<NotesResponse, Error> {
    // Get parser
    let parser_name = get_parser_name(db, body.parser_id).await?;
    let parser = find_parser(parser_name.as_str(), all_parsers)?;

    // Validate tags do not contain filtered tags
    let tags_by_note = body
        .requests
        .iter()
        .map(|create_note_request| &create_note_request.tags)
        .collect::<Vec<_>>();
    validate_tags(db, tags_by_note).await?;
    let filtered_tag_names = {
        let mut conn = db.acquire().await.map_err(|e| Error::Sqlx { source: e })?;
        card_tags::filtered_tag_names_on(&mut conn).await?
    };
    // The tags the notes' clozes give their cards, by note and card position
    let mut new_card_tags: Vec<(NoteId, Vec<Option<Vec<String>>>)> = Vec::new();

    let mut note_responses = Vec::new();
    let mut generate_files_requests = Vec::new();
    let mut tag_map: Option<HashMap<String, i64>> = if body.requests.len() > BULK_REQUEST_THRESHOLD
    {
        let tags: Vec<(String, i64)> = sqlx::query_as(r"SELECT name, id FROM tag")
            .bind(body.parser_id)
            .fetch_all(db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
        Some(tags.into_iter().collect::<HashMap<_, _>>())
    } else {
        None
    };
    let mut note_keyword_entries = Vec::new();
    let mut note_link_entries = Vec::new();
    let mut note_tag_entries = Vec::new();
    let mut card_entries = Vec::new();
    // (dst_note_id, dst_order, src_note_id, src_order)
    let mut inherit_entries: Vec<(NoteId, u32, NoteId, usize)> = Vec::new();
    // `mv:` directives, carried out once the notes' event is logged
    let mut move_entries: Vec<CardMove> = Vec::new();
    let mut new_tag_payloads: Vec<CreateTagPayload> = Vec::new();
    // One run of ids for the whole call, so notes created together sort next to each other.
    let note_ids = allocate_note_ids(db, body.requests.len()).await?;
    // Read once for every note, rather than parsing the settings again for each
    let external_config = read_external_config().ok();
    for (create_note_request, note_id) in body.requests.iter().zip(note_ids) {
        let CreateNoteRequest {
            data,
            keywords: extra_keywords,
            tags,
            is_suspended,
            custom_data,
        } = create_note_request;
        let mut tags = remove_ancestor_tags(tags);
        tags.sort();
        let custom_data_str = Value::Object(custom_data.clone());
        let (note_data, card_datas) = add_order_to_note_data(
            parser.as_ref(),
            data,
            external_config.as_ref().map(|c| &c.overlapper),
        )?;
        let note_card_tags =
            card_tags::tags_of_parsed_cards(&card_datas, &filtered_tag_names, false)?;
        // Check this note's `mv:` directives (with the earlier notes', so no card moves twice)
        // before anything of it is written
        let note_moves = card_datas
            .iter()
            .enumerate()
            .filter_map(|(i, card_data)| match card_data.inherit {
                Some(CardInheritance {
                    source,
                    mode: InheritMode::Move,
                }) => Some((note_id, (i + 1) as u32, source.note_id, source.order)),
                _ => None,
            })
            .collect::<Vec<_>>();
        if !note_moves.is_empty() {
            let mut conn = db.acquire().await.map_err(|e| Error::Sqlx { source: e })?;
            let mut moves = move_entries.clone();
            moves.extend(note_moves);
            check_card_moves(&mut conn, &moves).await?;
        }
        // Create note
        sqlx::query(r"INSERT INTO note (id, data, created_at, updated_at, parser_id, custom_data, usn) VALUES (?, ?, ?, ?, ?, ?, -1)")
            .bind(note_id)
            .bind(&note_data)
            .bind(at.timestamp())
            .bind(at.timestamp())
            .bind(body.parser_id)
            .bind(&custom_data_str)
            .execute(db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;

        // Create note keywords
        let all_keywords =
            extract_and_combine_keywords(parser.as_ref(), note_data.as_str(), extra_keywords)
                .map_err(Error::Library)?;
        note_keyword_entries.push((note_id, all_keywords.clone()));

        // Note Links
        note_link_entries.extend(
            parser
                .get_linked_notes_with_relations(&note_data)?
                .into_iter()
                .enumerate()
                .map(|(i, link)| NoteLink {
                    parent_note_id: note_id,
                    linked_note_id: None,
                    order: i as u32,
                    searched_keyword: note_data[link.range].to_string(),
                    matched_keyword: None,
                    score: None,
                    relation: link.relation,
                    linked_parser_name: None,
                }),
        );

        // Note Tags
        let (tag_ids, note_new_tag_payloads) = add_note_tags(db, &tags, &mut tag_map).await?;
        note_tag_entries.extend(tag_ids.into_iter().map(|tag_id| (note_id, tag_id)));
        new_tag_payloads.extend(note_new_tag_payloads);

        // Cards
        card_entries.extend(
            card_datas
                .iter()
                .enumerate()
                .map(|(i, card_data)| {
                    let order = (i + 1) as u32;
                    let mut card = Card::new(at);
                    card.note_id = note_id;
                    card.order = order;
                    card.back_type = card_data.back_type;
                    if *is_suspended {
                        card.special_state = Some(SpecialState::Suspended);
                    }
                    if let Some(ref uid) = card_data.cloze_uid {
                        let uid_str = uid.to_string();
                        if let serde_json::Value::Object(ref mut map) = card.custom_data {
                            map.insert("cloze_uid".to_string(), serde_json::Value::String(uid_str));
                        } else {
                            let mut map = serde_json::Map::new();
                            map.insert("cloze_uid".to_string(), serde_json::Value::String(uid_str));
                            card.custom_data = serde_json::Value::Object(map);
                        }
                    }
                    // Collect inheritance directives for post-creation update
                    if let Some(CardInheritance { source, mode }) = card_data.inherit {
                        let entry = (note_id, order, source.note_id, source.order);
                        match mode {
                            InheritMode::Copy => inherit_entries.push(entry),
                            InheritMode::Move => move_entries.push(entry),
                        }
                    }
                    card
                })
                .collect::<Vec<_>>(),
        );

        let note = Note {
            id: note_id,
            data: note_data,
            created_at: at,
            updated_at: at,
            parser_id: body.parser_id,
            custom_data: custom_data_str,
        };
        note_responses.push(NoteResponse::new(
            &note,
            parser_name.clone(),
            all_keywords
                .iter()
                .map(|(k, _)| k.clone())
                .collect::<Vec<_>>(),
            tags.clone(),
            None,
            card_datas.len(),
        ));

        // Parse note
        let generate_files_request = GenerateNoteFilesRequest {
            note_id: note.id,
            note_data: note.data.clone(),
            keywords: all_keywords
                .into_iter()
                .filter(|(_, embedded)| !embedded)
                .map(|(k, _)| k)
                .collect::<Vec<_>>(),
            linked_notes: None, // This is expensive so only done in `render_notes()`,
            custom_data: note.custom_data.as_object().unwrap().clone(),
            tags,
            card_tags: note_card_tags
                .iter()
                .enumerate()
                .filter_map(|(i, tags)| {
                    let tags = tags.clone().filter(|tags| !tags.is_empty())?;
                    Some((i as u32 + 1, tags))
                })
                .collect(),
        };
        generate_files_requests.push(generate_files_request);
        new_card_tags.push((note_id, note_card_tags));
    }

    // Create all note_keywords at the very end, in bulk
    create_note_keywords(db, &note_keyword_entries).await?;

    // Create all note_links at the very end, in bulk
    create_note_links(db, &note_link_entries).await?;

    // Create all note_tags at the very end, in bulk
    create_note_tags(db, &note_tag_entries).await?;

    // Create all cards at the very end, in bulk
    create_cards(db, &card_entries).await?;

    apply_srs_inheritance(db, &inherit_entries).await?;

    let mut card_tag_changes = card_tags::CardTagChanges::default();
    if new_card_tags
        .iter()
        .any(|(_, tags)| tags.iter().any(Option::is_some))
    {
        let mut tx = db.begin().await.map_err(|e| Error::Sqlx { source: e })?;
        for (note_id, tags) in &new_card_tags {
            card_tag_changes.extend(card_tags::set_note_card_tags(&mut tx, *note_id, tags).await?);
        }
        tx.commit().await.map_err(|e| Error::Sqlx { source: e })?;
    }

    // Create card files, without compiling. (There is no point in compiling if the linked notes are not updated.)
    notes_vcs::fill_linked_notes(db, &mut generate_files_requests).await?;
    let created_ids: Vec<NoteId> = generate_files_requests.iter().map(|r| r.note_id).collect();
    let include_cards = generates_render_files(parser.as_ref(), external_config.as_ref());
    let parse_notes_request = GenerateNoteFilesRequests {
        requests: generate_files_requests,
        overridden_output_raw_dir: None,
        include_cards,
        render: false,
        force_render: false,
        precomputed_cards: None,
        render_states: HashMap::new(),
    };
    let generated = create_note_files_bulk(parser.as_ref(), &parse_notes_request);
    // Commit whatever was written, even if some files failed.
    notes_vcs::commit_note_files(
        &notes_vcs::note_rel_paths(parser.get_parser_name(), &created_ids),
        &notes_vcs::commit_message("create", &created_ids),
    );
    for files in generated? {
        files.result?;
    }

    // Update config — only invalidate linked-note cache if any note has keywords or note links
    let has_keywords = note_keyword_entries.iter().any(|(_, ks)| !ks.is_empty());
    if has_keywords || !note_link_entries.is_empty() {
        let mut config = read_internal_config(db).await?;
        config.linked_notes_generated = false;
        write_internal_config(db, &config).await?;
    }

    // Log event
    let mut event_id = None;
    if log && !note_responses.is_empty() {
        let mut snapshots = Vec::with_capacity(note_responses.len());
        for note_response in &note_responses {
            let snapshot = fetch_note_snapshot(
                db,
                note_response.id,
                &note_response.data,
                note_response.created_at,
                note_response.parser_id,
                &Value::Object(note_response.custom_data.clone()),
            )
            .await?;
            snapshots.push(snapshot);
        }
        let payload = CreateNotesPayload {
            notes: snapshots,
            card_links: Vec::new(),
            restored_tags: Vec::new(),
        };
        let note_event = (
            EventType::CreateNotes,
            serde_json::to_value(&payload).map_err(|e| {
                Error::Library(LibraryError::InvalidConfig(format!(
                    "failed to serialize create notes payload: {e}"
                )))
            })?,
        );
        if new_tag_payloads.is_empty() {
            event_id = insert_events(db, &[note_event], at, None)
                .await?
                .first()
                .copied();
        } else {
            let mut events: Vec<(EventType, Value)> = new_tag_payloads
                .into_iter()
                .map(|p| {
                    Ok::<_, Error>((
                        EventType::CreateTag,
                        serde_json::to_value(&p).map_err(|e| {
                            Error::Library(LibraryError::InvalidConfig(format!(
                                "failed to serialize create tag payload: {e}"
                            )))
                        })?,
                    ))
                })
                .collect::<Result<Vec<_>, _>>()?;
            events.push(note_event);
            event_id = Some(create_event_group(db, events, at).await?);
        }
    }

    // After the event, which holds the cards as created, so undoing the moves restores them
    let move_event_id = move_cards(db, &move_entries, at, log).await?;
    if let (Some(leader), Some(move_event_id)) = (event_id, move_event_id) {
        join_event_group(db, leader, move_event_id).await?;
    }
    // Last in the group, so an undo takes the tags back before it deletes the cards
    if log {
        event_id = card_tags::log_card_tag_changes(db, card_tag_changes, at, event_id)
            .await?
            .or(event_id);
    }

    Ok(NotesResponse {
        notes: note_responses,
        event_id,
    })
}

/// Create notes from snapshots (used when applying the undo of a `DeleteNotes` event).
/// Inserts notes with their specific IDs, keywords, tags, and cards.
/// No file generation is performed.
#[expect(clippy::too_many_lines)]
pub(crate) async fn create_notes_event(
    db: &SqlitePool,
    payload: CreateNotesPayload,
    log: bool,
) -> Result<(), Error> {
    restore_tags(db, &payload.restored_tags).await?;
    for snapshot in &payload.notes {
        let NoteSnapshot {
            id,
            data,
            created_at,
            parser_id,
            custom_data,
            keywords,
            tags,
            cards,
        } = snapshot;

        // Insert note with specific ID
        sqlx::query(
            r"INSERT INTO note (id, data, created_at, updated_at, parser_id, custom_data, usn) VALUES (?, ?, ?, ?, ?, ?, -1)",
        )
        .bind(id)
        .bind(data)
        .bind(created_at.timestamp())
        .bind(created_at.timestamp())
        .bind(parser_id)
        .bind(custom_data)
        .execute(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;

        // Insert keywords (non-embedded only in snapshot; treat all as non-embedded)
        if !keywords.is_empty() {
            create_note_keywords(
                db,
                &[(*id, keywords.iter().map(|k| (k.clone(), false)).collect())],
            )
            .await?;
        }

        // Insert tags — create tags if they don't exist (do NOT log tag creation)
        let mut tag_ids: Vec<i64> = Vec::new();
        for tag_name in tags {
            let existing_tag_id: Option<i64> =
                sqlx::query_scalar(r"SELECT id FROM tag WHERE name = ? LIMIT 1")
                    .bind(tag_name)
                    .fetch_optional(db)
                    .await
                    .map_err(|e| Error::Sqlx { source: e })?;
            let tag_id = if let Some(tag_id) = existing_tag_id {
                tag_id
            } else {
                let tag_response = create_tag(
                    db,
                    CreateTagRequest {
                        name: tag_name.clone(),
                        description: String::new(),
                        query: None,
                        auto_delete: DEFAULT_TAG_AUTO_DELETE,
                        reschedule: true,
                    },
                    false,
                )
                .await?;
                tag_response.id
            };
            tag_ids.push(tag_id);
        }
        if !tag_ids.is_empty() {
            create_note_tags(
                db,
                &tag_ids
                    .into_iter()
                    .map(|tid| (*id, tid))
                    .collect::<Vec<_>>(),
            )
            .await?;
        }

        // Insert cards with specific IDs
        if !cards.is_empty() {
            let restored_at = Utc::now().timestamp();
            execute_batched_query(db, cards, max_rows_for(16), async |db, chunk| {
                let query_str = format!(
                    "INSERT INTO card (id, note_id, \"order\", back_type, created_at, updated_at, due, stability, stability_fast, difficulty, desired_retention, special_state, state, flag, custom_data, usn) VALUES {}",
                    placeholders_2d(chunk.len(), 16)
                );
                let mut query = sqlx::query(AssertSqlSafe(query_str));
                for card in chunk {
                    query = query.bind(card.id);
                    query = query.bind(id);
                    query = query.bind(card.order);
                    query = query.bind(card.back_type);
                    query = query.bind(restored_at);
                    query = query.bind(restored_at);
                    query = query.bind(card.due.timestamp());
                    query = query.bind(card.stability);
                    query = query.bind(card.stability_fast);
                    query = query.bind(card.difficulty);
                    query = query.bind(card.desired_retention);
                    query = query.bind(card.special_state);
                    query = query.bind(card.state);
                    query = query.bind(card.flag);
                    query = query.bind(&card.custom_data);
                    query = query.bind(-1);
                }
                query
                    .execute(db)
                    .await
                    .map_err(|e| Error::Sqlx { source: e })?;
                Ok(())
            })
            .await?;
        }
    }

    // Reattach what deleting the cards detached, when undoing a delete
    for links in &payload.card_links {
        restore_card_links(db, links).await?;
    }

    if log {
        insert_events(
            db,
            &[(
                crate::model::EventType::CreateNotes,
                serde_json::to_value(&payload).map_err(|e| {
                    Error::Library(LibraryError::InvalidConfig(format!(
                        "failed to serialize create notes payload: {e}"
                    )))
                })?,
            )],
            chrono::Utc::now(),
            None,
        )
        .await?;
    }

    Ok(())
}

/// Gives a recreated card back its reviews, unless another card has them since, and its filtered
/// tags, those that still exist. The reviews are sent at the next sync, since the other replicas
/// unlinked them too if the delete reached them.
async fn restore_card_links(db: &SqlitePool, links: &CardLinks) -> Result<(), Error> {
    execute_batched_query(
        db,
        &links.review_log_ids,
        MAX_ROWS_IN_QUERY,
        async |db, chunk| {
            let query_str = format!(
                "UPDATE review_log SET card_id = ?, usn = -1 WHERE id IN ({}) AND card_id IS NULL",
                placeholders(chunk.len())
            );
            let mut query = sqlx::query(AssertSqlSafe(query_str)).bind(links.card_id);
            for id in chunk {
                query = query.bind(id);
            }
            query
                .execute(db)
                .await
                .map_err(|e| Error::Sqlx { source: e })?;
            Ok(())
        },
    )
    .await?;
    for tag_id in &links.filtered_tag_ids {
        sqlx::query(
            r"INSERT OR IGNORE INTO card_tag (card_id, tag_id) SELECT ?, id FROM tag WHERE id = ?",
        )
        .bind(links.card_id)
        .bind(tag_id)
        .execute(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    }
    Ok(())
}

pub async fn create_note_keywords(
    db: &SqlitePool,
    note_id_with_keywords: &[(NoteId, Vec<(String, bool)>)],
) -> Result<(), Error> {
    let rows = note_id_with_keywords
        .iter()
        .flat_map(|(note_id, ks)| ks.iter().map(|k| (*note_id, k)))
        .collect::<Vec<_>>();
    execute_batched_query(db, &rows, MAX_ROWS_IN_QUERY, async |db, chunk| {
        let query_str = format!(
            "INSERT INTO note_keyword (note_id, keyword, embedded) VALUES {}",
            placeholders_2d(chunk.len(), 3)
        );
        let mut query = sqlx::query(AssertSqlSafe(query_str));
        for (note_id, (keyword, embedded)) in chunk {
            query = query.bind(note_id);
            query = query.bind(keyword);
            query = query.bind(i32::from(*embedded));
        }
        query
            .execute(db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
        Ok(())
    })
    .await
}

pub async fn create_note_links(
    db: &SqlitePool,
    note_link_entries: &[NoteLink],
) -> Result<(), Error> {
    let mut conn = db.acquire().await.map_err(|e| Error::Sqlx { source: e })?;
    create_note_links_on(&mut conn, note_link_entries).await
}

pub(crate) async fn create_note_links_on(
    conn: &mut sqlx::sqlite::SqliteConnection,
    note_link_entries: &[NoteLink],
) -> Result<(), Error> {
    for chunk in note_link_entries.chunks(max_rows_for(7)) {
        let query_str = format!(
            "INSERT INTO note_link (parent_note_id, linked_note_id, \"order\", searched_keyword, matched_keyword, score, relation) VALUES {}",
            placeholders_2d(chunk.len(), 7)
        );
        let mut query = sqlx::query(AssertSqlSafe(query_str));
        for NoteLink {
            parent_note_id,
            linked_note_id,
            order,
            searched_keyword,
            matched_keyword,
            score,
            relation,
            linked_parser_name: _,
        } in chunk
        {
            query = query.bind(parent_note_id);
            query = query.bind(linked_note_id);
            query = query.bind(order);
            query = query.bind(searched_keyword);
            query = query.bind(matched_keyword);
            query = query.bind(score);
            query = query.bind(relation);
        }
        query
            .execute(&mut *conn)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
    }
    Ok(())
}

pub async fn create_note_tags(
    db: &SqlitePool,
    note_tag_entries: &[(NoteId, TagId)],
) -> Result<(), Error> {
    // A repeated tag name resolves to the same pair, which would violate `note_tag`'s primary key.
    let note_tag_entries: Vec<(NoteId, TagId)> =
        note_tag_entries.iter().unique().copied().collect();
    execute_batched_query(
        db,
        &note_tag_entries,
        MAX_ROWS_IN_QUERY,
        async |db, chunk| {
            let query_str = format!(
                "INSERT INTO note_tag (note_id, tag_id) VALUES {}",
                placeholders_2d(chunk.len(), 2)
            );
            let mut query = sqlx::query(AssertSqlSafe(query_str));
            for (note_id, tag_id) in chunk {
                query = query.bind(note_id);
                query = query.bind(tag_id);
            }
            query
                .execute(db)
                .await
                .map_err(|e| Error::Sqlx { source: e })?;
            Ok(())
        },
    )
    .await
}

/// After newly created cards have been inserted into the database, copy SRS fields and review
/// history from a source card to each card that carried an `inh:NOTE_ID/ORDER` cloze setting.
///
/// `inherit_entries` is a list of `(dst_note_id, dst_order, src_note_id, src_order)`.
pub(super) async fn apply_srs_inheritance(
    db: &SqlitePool,
    inherit_entries: &[(NoteId, u32, NoteId, usize)],
) -> Result<(), Error> {
    let mut conn = db.acquire().await.map_err(|e| Error::Sqlx { source: e })?;
    apply_srs_inheritance_on(&mut conn, inherit_entries).await
}

pub(crate) async fn apply_srs_inheritance_on(
    conn: &mut sqlx::sqlite::SqliteConnection,
    inherit_entries: &[(NoteId, u32, NoteId, usize)],
) -> Result<(), Error> {
    for &(dst_note_id, dst_order, src_note_id, src_order) in inherit_entries {
        let src_card: Option<Card> =
            sqlx::query_as(r#"SELECT * FROM card WHERE note_id = ? AND "order" = ?"#)
                .bind(src_note_id)
                .bind(src_order as u32)
                .fetch_optional(&mut *conn)
                .await
                .map_err(|e| Error::Sqlx { source: e })?;

        let src_card = src_card.ok_or_else(|| {
            Error::Library(LibraryError::Card(CardErrorKind::InvalidInput(format!(
                "`inh:` source card not found: note_id={}, order={src_order}",
                src_note_id.letters()
            ))))
        })?;

        let dst_card_id: Option<CardId> =
            sqlx::query_scalar(r#"SELECT id FROM card WHERE note_id = ? AND "order" = ?"#)
                .bind(dst_note_id)
                .bind(dst_order)
                .fetch_optional(&mut *conn)
                .await
                .map_err(|e| Error::Sqlx { source: e })?;

        let dst_card_id = dst_card_id.ok_or_else(|| {
            Error::Library(LibraryError::Card(CardErrorKind::InvalidInput(format!(
                "`inh:` destination card not found: note_id={}, order={dst_order}",
                dst_note_id.letters()
            ))))
        })?;

        sqlx::query(
            r#"UPDATE card SET stability = ?, stability_fast = ?, difficulty = ?, desired_retention = ?,
               state = ?, due = ?, special_state = ?
               WHERE note_id = ? AND "order" = ?"#,
        )
        .bind(src_card.stability)
        .bind(src_card.stability_fast)
        .bind(src_card.difficulty)
        .bind(src_card.desired_retention)
        .bind(src_card.state)
        .bind(src_card.due.timestamp())
        .bind(src_card.special_state)
        .bind(dst_note_id)
        .bind(dst_order)
        .execute(&mut *conn)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;

        copy_review_logs_on(&mut *conn, src_card.id, &[dst_card_id]).await?;
    }
    Ok(())
}

/// Copy review history from a source card to destination cards.
/// This is so that if the card's scheduling params are ever manually computed from the review logs, they will be correct.
pub(crate) async fn copy_review_logs_on(
    conn: &mut sqlx::sqlite::SqliteConnection,
    src_card_id: CardId,
    dst_card_ids: &[CardId],
) -> Result<(), Error> {
    // Ordered so the copies get ids in the same relative order as the source rows, which
    // `effective_review_logs` relies on to break ties within the same second.
    // Crams are copied too: they are part of the history the card's statistics show.
    let review_logs = fetch_review_logs(&mut *conn, src_card_id).await?;
    for dst_card_id in dst_card_ids {
        let ids = next_ids(&mut *conn, IdTable::ReviewLog, review_logs.len()).await?;
        for (log, id) in review_logs.iter().zip(ids) {
            // `kind` is copied along with the rest: dropping forget markers here would give the
            // inheriting card the memory state its source would have had if it had never been
            // forgotten.
            sqlx::query(
                r"INSERT INTO review_log (id, card_id, reviewed_at, kind, rating, scheduler_name,
                   scheduled_time, recall_duration, rate_duration, previous_state, tag_id,
                   custom_data, usn)
                   VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, -1)",
            )
            .bind(id)
            .bind(dst_card_id)
            .bind(log.reviewed_at.timestamp())
            .bind(log.kind)
            .bind(log.rating)
            .bind(&log.scheduler_name)
            .bind(log.scheduled_time)
            .bind(log.recall_duration)
            .bind(log.rate_duration)
            .bind(log.previous_state)
            .bind(log.tag_id)
            .bind(&log.custom_data)
            .execute(&mut *conn)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
        }
    }
    Ok(())
}

pub async fn create_cards(db: &SqlitePool, card_entries: &[Card]) -> Result<(), Error> {
    let mut conn = db.acquire().await.map_err(|e| Error::Sqlx { source: e })?;
    create_cards_on(&mut conn, card_entries).await
}

pub(crate) async fn create_cards_on(
    conn: &mut sqlx::sqlite::SqliteConnection,
    card_entries: &[Card],
) -> Result<(), Error> {
    let ids = next_ids(&mut *conn, IdTable::Card, card_entries.len()).await?;
    for (chunk, id_chunk) in card_entries
        .chunks(max_rows_for(16))
        .zip(ids.chunks(max_rows_for(16)))
    {
        let query_str = format!(
            "INSERT INTO card (id, note_id, \"order\", back_type, created_at, updated_at, due, stability, stability_fast, difficulty, desired_retention, special_state, state, flag, custom_data, usn) VALUES {}",
            placeholders_2d(chunk.len(), 16)
        );
        let mut query = sqlx::query(AssertSqlSafe(query_str));
        for (card, id) in chunk.iter().zip(id_chunk) {
            query = query.bind(id);
            query = query.bind(card.note_id);
            query = query.bind(card.order);
            query = query.bind(card.back_type);
            query = query.bind(card.created_at.timestamp());
            query = query.bind(card.updated_at.timestamp());
            query = query.bind(card.due.timestamp());
            query = query.bind(card.stability);
            query = query.bind(card.stability_fast);
            query = query.bind(card.difficulty);
            query = query.bind(card.desired_retention);
            query = query.bind(card.special_state);
            query = query.bind(card.state);
            query = query.bind(card.flag);
            query = query.bind(&card.custom_data);
            query = query.bind(-1);
        }
        query
            .execute(&mut *conn)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
    }
    Ok(())
}

async fn add_note_tags(
    db: &SqlitePool,
    tags: &[String],
    tag_map: &mut Option<HashMap<String, i64>>,
) -> Result<(Vec<i64>, Vec<CreateTagPayload>), Error> {
    let mut tag_ids = Vec::new();
    let mut new_tag_payloads = Vec::new();
    for tag_name in tags {
        let tag_id_opt: Option<i64> = if let &mut Some(ref tag_mapping) = tag_map {
            let tag_id_res = tag_mapping.get(tag_name);
            tag_id_res.copied()
        } else {
            // Try to get tag_id
            let tag_opt: Option<i64> =
                sqlx::query_scalar(r"SELECT id FROM tag WHERE name = ? LIMIT 1")
                    .bind(tag_name)
                    .fetch_optional(db)
                    .await
                    .map_err(|e| Error::Sqlx { source: e })?;
            tag_opt
        };
        let should_create_tag = tag_id_opt.is_none();
        if let Some(tag_id) = tag_id_opt {
            tag_ids.push(tag_id);
        }
        if should_create_tag {
            // Tag does not exist, so a new one should be created.
            let create_tag_request = CreateTagRequest {
                name: tag_name.clone(),
                description: String::new(),
                query: None,
                auto_delete: DEFAULT_TAG_AUTO_DELETE,
                reschedule: true,
            };
            let tag_response = create_tag(db, create_tag_request, false).await?;
            tag_ids.push(tag_response.id);
            new_tag_payloads.push(CreateTagPayload {
                id: Some(tag_response.id),
                name: tag_name.clone(),
                description: String::new(),
                query: None,
                auto_delete: DEFAULT_TAG_AUTO_DELETE,
                reschedule: true,
                created_at: tag_response.created_at,
                updated_at: tag_response.updated_at,
                note_ids: vec![],
                card_ids: vec![],
                review_log_ids: vec![],
            });

            // Add to tag_map for following create note requests
            if let &mut Some(ref mut tag_mapping) = tag_map {
                tag_mapping.insert(tag_name.clone(), tag_response.id);
            }
        }
    }
    Ok((tag_ids, new_tag_payloads))
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use serde_json::Map;
    use sqlx::SqlitePool;

    use super::*;
    use crate::api::note::create_notes;
    use crate::api::parser::tests::create_parser_helper;
    use crate::api::review::submit_study_action;
    use crate::model::Card;
    use crate::model::ReviewLog;
    use crate::parsers::get_all_parsers;
    use crate::schema::note::CreateNoteRequest;
    use crate::schema::note::CreateNotesRequest;
    use crate::schema::review::RatingSubmission;
    use crate::schema::review::StudyAction;
    use crate::schema::review::SubmitStudyActionRequest;

    /// Creates a note with a single cloze and returns `(note_id, card)`.
    async fn create_single_cloze_note(pool: &SqlitePool, data: &str) -> (NoteId, Card, i64) {
        let parser = create_parser_helper(pool, "markdown").await;
        let res = create_notes(
            pool,
            CreateNotesRequest {
                parser_id: parser.id,
                requests: vec![CreateNoteRequest {
                    data: data.to_string(),
                    keywords: vec![],
                    tags: vec![],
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
        let note_id = res.notes[0].id;
        let card: Card = sqlx::query_as(r#"SELECT * FROM card WHERE note_id = ? AND "order" = 1"#)
            .bind(note_id)
            .fetch_one(pool)
            .await
            .unwrap();
        (note_id, card, parser.id)
    }

    /// `inh:NOTE_ID/ORDER` on a newly created card copies all SRS fields from the source card.
    #[sqlx::test]
    async fn test_create_note_inherit_copies_srs_data(pool: SqlitePool) {
        // Step 1: Create the source note and give its card non-default SRS data by rating it.
        let (src_note_id, src_card, parser_id) =
            create_single_cloze_note(&pool, "{{ source }}").await;
        submit_study_action(
            &pool,
            SubmitStudyActionRequest {
                scheduler_name: "fsrs".to_string(),
                action: StudyAction::Rate(RatingSubmission {
                    card_id: src_card.id,
                    rating: 4,
                    recall_duration: chrono::Duration::seconds(5),
                    rate_duration: chrono::Duration::seconds(2),
                    tag_id: None,
                }),
                action_id: Some(crate::api::review::new_action_id()),
            },
            Utc::now(),
        )
        .await
        .unwrap();
        let src_card_after_review: Card = sqlx::query_as(r"SELECT * FROM card WHERE id = ?")
            .bind(src_card.id)
            .fetch_one(&pool)
            .await
            .unwrap();
        // Sanity-check: the review must have changed the SRS fields.
        assert_ne!(src_card_after_review.stability, src_card.stability);

        // Step 2: Create a new note whose card inherits from the source card.
        let inherit_data = format!("{{{{[inh:{src_note_id}/1] destination }}}}");
        let res = create_notes(
            &pool,
            CreateNotesRequest {
                parser_id,
                requests: vec![CreateNoteRequest {
                    data: inherit_data,
                    keywords: vec![],
                    tags: vec![],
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
        let dst_note_id = res.notes[0].id;

        // Step 3: Verify the destination card's SRS fields match the source card's.
        let dst_card: Card =
            sqlx::query_as(r#"SELECT * FROM card WHERE note_id = ? AND "order" = 1"#)
                .bind(dst_note_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(dst_card.stability, src_card_after_review.stability);
        assert_eq!(dst_card.difficulty, src_card_after_review.difficulty);
        assert_eq!(
            dst_card.desired_retention,
            src_card_after_review.desired_retention
        );
        assert_eq!(dst_card.state, src_card_after_review.state);
        assert_eq!(
            dst_card.due.timestamp(),
            src_card_after_review.due.timestamp()
        );
        assert_eq!(dst_card.special_state, src_card_after_review.special_state);

        // Step 4: Verify the review history was also inherited.
        let src_review_logs: Vec<ReviewLog> =
            sqlx::query_as(r"SELECT * FROM review_log WHERE card_id = ?")
                .bind(src_card.id)
                .fetch_all(&pool)
                .await
                .unwrap();
        let dst_review_logs: Vec<ReviewLog> =
            sqlx::query_as(r"SELECT * FROM review_log WHERE card_id = ?")
                .bind(dst_card.id)
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(
            src_review_logs.len(),
            dst_review_logs.len(),
            "review log count mismatch"
        );
        for (src_log, dst_log) in src_review_logs.iter().zip(dst_review_logs.iter()) {
            assert_eq!(dst_log.card_id, Some(dst_card.id));
            assert_eq!(
                dst_log.reviewed_at.timestamp(),
                src_log.reviewed_at.timestamp()
            );
            assert_eq!(dst_log.rating, src_log.rating);
            assert_eq!(dst_log.scheduler_name, src_log.scheduler_name);
            assert_eq!(dst_log.scheduled_time, src_log.scheduled_time);
            assert_eq!(dst_log.recall_duration, src_log.recall_duration);
            assert_eq!(dst_log.rate_duration, src_log.rate_duration);
            assert_eq!(dst_log.previous_state, src_log.previous_state);
            // Forget markers must come across too: dropping them would give the inheriting card
            // the memory state its source would have had if it had never been forgotten.
            assert_eq!(dst_log.kind, src_log.kind);
            assert_eq!(dst_log.tag_id, src_log.tag_id);
            assert_eq!(dst_log.custom_data, src_log.custom_data);
        }
    }

    /// `inh:` referencing a non-existent card returns an error.
    #[sqlx::test]
    async fn test_create_note_inherit_missing_source_returns_error(pool: SqlitePool) {
        let parser = create_parser_helper(&pool, "markdown").await;
        let res = create_notes(
            &pool,
            CreateNotesRequest {
                parser_id: parser.id,
                requests: vec![CreateNoteRequest {
                    data: "{{[inh:99999/1] destination }}".to_string(),
                    keywords: vec![],
                    tags: vec![],
                    is_suspended: false,
                    custom_data: Map::new(),
                }],
            },
            Utc::now(),
            &get_all_parsers(),
            false,
        )
        .await;
        assert!(res.is_err());
        let err = res.unwrap_err().to_string();
        assert!(
            err.contains("inh:"),
            "expected error mentioning `inh:`, got: {err}"
        );
    }
}
