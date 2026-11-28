use sqlx::AssertSqlSafe;
use sqlx::sqlite::SqlitePool;

use crate::Error;
use crate::LibraryError;
use crate::TagErrorKind;
use crate::api::MAX_ROWS_IN_QUERY;
use crate::api::card::create_card_tags;
use crate::api::placeholders_2d;
use crate::model::TagId;
use crate::search::evaluator::Evaluator;
use crate::search::evaluator::extract_tag_predicates;

pub async fn verify_filtered_tag_query(db: &SqlitePool, query: &str) -> Result<(), Error> {
    let tag_predicates = extract_tag_predicates(query)?;
    if tag_predicates.is_empty() {
        return Ok(());
    }
    let existing_filtered_tags: Vec<String> =
        sqlx::query_scalar(r"SELECT name FROM tag WHERE query IS NOT NULL")
            .fetch_all(db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
    if tag_predicates.iter().any(|pred| {
        existing_filtered_tags
            .iter()
            .any(|name| pred.matches_tag(name))
    }) {
        return Err(Error::Library(LibraryError::Tag(
            TagErrorKind::InvalidInput(
                "Cannot create a filtered tag that depends on another filtered tag.".to_string(),
            ),
        )));
    }
    Ok(())
}

pub async fn tag_cards_from_query(
    db: &SqlitePool,
    query: &str,
    tag_id: TagId,
) -> Result<(), Error> {
    let evaluator = Evaluator::new(query);
    let card_ids = evaluator.get_card_ids(db).await?;
    let card_tag_entries = card_ids
        .into_iter()
        .map(|card_id| (card_id, tag_id))
        .collect::<Vec<_>>();
    create_card_tags(db, &card_tag_entries).await?;
    Ok(())
}

pub async fn rebuild_tag(db: &SqlitePool, id: i64) -> Result<(), Error> {
    // NOTE: Filtered tags are only rebuilt on request, never when notes are created or updated. Most queries depend on card state (due, state, ...), which changes outside note writes, and review snapshot tags must keep the set they were built with.
    // Verify tag has a query, so it can be rebuilt
    let (tag,): (Option<String>,) = sqlx::query_as(r"SELECT query FROM tag WHERE id = ?")
        .bind(id)
        .fetch_one(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    match tag {
        Some(query) => {
            // Evaluate the query first so an invalid query or missing reference never wipes out
            // the filtered tag's existing cards.
            let card_ids = Evaluator::new(query.as_str()).get_card_ids(db).await?;

            // Replace card tags atomically in a single transaction.
            let mut tx = db.begin().await.map_err(|e| Error::Sqlx { source: e })?;
            sqlx::query(r"DELETE FROM card_tag WHERE tag_id = ?")
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(|e| Error::Sqlx { source: e })?;
            for chunk in card_ids.chunks(MAX_ROWS_IN_QUERY) {
                let query_str = format!(
                    "INSERT INTO card_tag (card_id, tag_id) VALUES {}",
                    placeholders_2d(chunk.len(), 2)
                );
                let mut q = sqlx::query(AssertSqlSafe(query_str));
                for card_id in chunk {
                    q = q.bind(card_id).bind(id);
                }
                q.execute(&mut *tx)
                    .await
                    .map_err(|e| Error::Sqlx { source: e })?;
            }
            sqlx::query(r"UPDATE tag SET updated_at = strftime('%s', 'now') WHERE id = ?")
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(|e| Error::Sqlx { source: e })?;
            tx.commit().await.map_err(|e| Error::Sqlx { source: e })?;
        }
        None => {
            return Err(Error::Library(LibraryError::Tag(
                TagErrorKind::InvalidInput(
                    "Cannot rebuild a tag that does not have a query.".to_string(),
                ),
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use serde_json::Map;

    use super::*;
    use crate::api::note::create_notes;
    use crate::api::parser::tests::create_parser_helper;
    use crate::api::tag::create_tag;
    use crate::api::tag::update_tag;
    use crate::model::Card;
    use crate::model::CardTag;
    use crate::model::Tag;
    use crate::parsers::get_all_parsers;
    use crate::schema::note::CreateNoteRequest;
    use crate::schema::note::CreateNotesRequest;
    use crate::schema::tag::CreateTagRequest;
    use crate::schema::tag::TagSelector;
    use crate::schema::tag::UpdateTagRequest;

    #[sqlx::test]
    async fn test_create_filtered_tag(pool: SqlitePool) -> () {
        // Create parser
        let parser = create_parser_helper(&pool, "markdown").await;

        // Create a note with a tag
        let create_note_request_1 = CreateNoteRequest {
            data: "Test data {{1}}".to_string(),
            keywords: vec![],
            tags: vec!["math".to_string()],
            is_suspended: false,
            custom_data: Map::new(),
        };

        // Create a note without a tag
        let create_note_request_2 = CreateNoteRequest {
            data: "Test data {{2}}".to_string(),
            keywords: vec![],
            tags: vec![],
            is_suspended: false,
            custom_data: Map::new(),
        };
        let request = CreateNotesRequest {
            parser_id: parser.id,
            requests: vec![create_note_request_1.clone(), create_note_request_2.clone()],
        };
        let create_notes_res =
            create_notes(&pool, request, Utc::now(), &get_all_parsers(), false).await;
        assert!(create_notes_res.is_ok());

        // Create a filtered tag
        let request = CreateTagRequest {
            name: "test filtered tag".to_string(),
            description: String::new(),
            query: Some("tag=math".to_string()),
            auto_delete: false,
            reschedule: true,
        };
        let tag_res = create_tag(&pool, request, false).await;
        assert!(tag_res.is_ok());

        // Verify note's cards are tagged with a filtered tag
        let filtered_tag_id = tag_res.unwrap().id;
        let card_tags: Vec<CardTag> = sqlx::query_as(r"SELECT * FROM card_tag WHERE tag_id = ?")
            .bind(filtered_tag_id)
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(card_tags.len(), 1);
        let card_tag = &card_tags[0];
        let cards: Vec<Card> = sqlx::query_as(r"SELECT * FROM card WHERE note_id = ?")
            .bind(create_notes_res.unwrap().notes[0].id)
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(card_tag.card_id, cards[0].id);
    }

    #[sqlx::test]
    async fn test_filtered_tag_dependence_error(pool: SqlitePool) -> () {
        // Create a filtered tag
        let request = CreateTagRequest {
            name: "test filtered tag".to_string(),
            description: String::new(),
            query: Some("tag=math".to_string()),
            auto_delete: false,
            reschedule: true,
        };
        let tag_res = create_tag(&pool, request, false).await;
        assert!(tag_res.is_ok());

        // Create a filtered tag that depends on the previous filtered tag
        let request = CreateTagRequest {
            name: "test filtered tag 2".to_string(),
            description: String::new(),
            query: Some("ball tag=\"test filtered tag\"".to_string()),
            auto_delete: false,
            reschedule: true,
        };
        let tag_res = create_tag(&pool, request, false).await;
        assert!(tag_res.is_err());

        // Verify note is tagged with a filtered tag
        let tags: Vec<Tag> = sqlx::query_as(r"SELECT * FROM tag")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(tags.len(), 1);
    }

    #[sqlx::test]
    async fn test_update_filtered_tag(pool: SqlitePool) -> () {
        // Create parser
        let parser = create_parser_helper(&pool, "markdown").await;

        // Create a note with a tag
        let create_note_request_1 = CreateNoteRequest {
            data: "Test data {{1}}".to_string(),
            keywords: vec![],
            tags: vec!["math".to_string()],
            is_suspended: false,
            custom_data: Map::new(),
        };

        // Create a note without a tag
        let create_note_request_2 = CreateNoteRequest {
            data: "Test data {{2}}".to_string(),
            keywords: vec![],
            tags: vec![],
            is_suspended: false,
            custom_data: Map::new(),
        };
        let request = CreateNotesRequest {
            parser_id: parser.id,
            requests: vec![create_note_request_1.clone(), create_note_request_2.clone()],
        };
        let create_notes_res =
            create_notes(&pool, request, Utc::now(), &get_all_parsers(), false).await;
        assert!(create_notes_res.is_ok());
        let create_notes = create_notes_res.unwrap();

        // Create a filtered tag
        let request = CreateTagRequest {
            name: "test filtered tag".to_string(),
            description: String::new(),
            query: Some("tag=math".to_string()),
            auto_delete: false,
            reschedule: true,
        };
        let tag_res = create_tag(&pool, request, false).await;
        assert!(tag_res.is_ok());
        let filtered_tag_id = tag_res.unwrap().id;

        // Verify note's cards are tagged with a filtered tag
        let card_tags: Vec<CardTag> = sqlx::query_as(r"SELECT * FROM card_tag WHERE tag_id = ?")
            .bind(filtered_tag_id)
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(card_tags.len(), 1);
        let card_tag = &card_tags[0];
        let cards: Vec<Card> = sqlx::query_as(r"SELECT * FROM card WHERE note_id = ?")
            .bind(create_notes.notes[0].id)
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(card_tag.card_id, cards[0].id);

        // Update filtered tag
        let request = UpdateTagRequest {
            tag_to_modify: TagSelector::Id(filtered_tag_id),
            name: None,
            description: None,
            query: Some(Some("-tag=math".to_string())),
            auto_delete: None,
            reschedule: None,
        };
        let tag_res = update_tag(&pool, request, false).await;
        assert!(tag_res.is_ok());

        // Verify a different note is tagged with a filtered tag
        let card_tags: Vec<CardTag> = sqlx::query_as(r"SELECT * FROM card_tag WHERE tag_id = ?")
            .bind(filtered_tag_id)
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(card_tags.len(), 1);
        let card_tag = &card_tags[0];
        let cards: Vec<Card> = sqlx::query_as(r"SELECT * FROM card WHERE note_id = ?")
            .bind(create_notes.notes[1].id)
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(card_tag.card_id, cards[0].id);
    }

    #[sqlx::test]
    async fn test_rebuild_tag(pool: SqlitePool) -> () {
        // Create parser
        let parser = create_parser_helper(&pool, "markdown").await;

        // Create a note with a tag
        let create_note_request_1 = CreateNoteRequest {
            data: "Test data {{1}}".to_string(),
            keywords: vec![],
            tags: vec!["math".to_string()],
            is_suspended: false,
            custom_data: Map::new(),
        };

        // Create a note without a tag
        let create_note_request_2 = CreateNoteRequest {
            data: "Test data {{2}}".to_string(),
            keywords: vec![],
            tags: vec![],
            is_suspended: false,
            custom_data: Map::new(),
        };
        let request = CreateNotesRequest {
            parser_id: parser.id,
            requests: vec![create_note_request_1.clone(), create_note_request_2.clone()],
        };
        let create_notes_res =
            create_notes(&pool, request, Utc::now(), &get_all_parsers(), false).await;
        assert!(create_notes_res.is_ok());
        let create_notes_response = create_notes_res.unwrap();

        // Create a filtered tag
        let request = CreateTagRequest {
            name: "test filtered tag".to_string(),
            description: String::new(),
            query: Some("tag=math".to_string()),
            auto_delete: false,
            reschedule: true,
        };
        let tag_res = create_tag(&pool, request, false).await;
        assert!(tag_res.is_ok());
        let filtered_tag_id = tag_res.unwrap().id;

        // Verify note's cards are tagged with a filtered tag
        let card_tags: Vec<CardTag> = sqlx::query_as(r"SELECT * FROM card_tag WHERE tag_id = ?")
            .bind(filtered_tag_id)
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(card_tags.len(), 1);
        let card_tag = &card_tags[0];
        let cards: Vec<Card> = sqlx::query_as(r"SELECT * FROM card WHERE note_id = ?")
            .bind(create_notes_response.notes[0].id)
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(card_tag.card_id, cards[0].id);

        // Insert a note that matches the filtered tag query
        let create_note_request_3 = CreateNoteRequest {
            data: "Test data {{3}}".to_string(),
            keywords: vec![],
            tags: vec!["math".to_string()],
            is_suspended: false,
            custom_data: Map::new(),
        };
        let request = CreateNotesRequest {
            parser_id: parser.id,
            requests: vec![create_note_request_3.clone()],
        };
        let create_notes_res =
            create_notes(&pool, request, Utc::now(), &get_all_parsers(), false).await;
        assert!(create_notes_res.is_ok());
        let create_notes_response_2 = create_notes_res.unwrap();
        let cards_2: Vec<Card> = sqlx::query_as(r"SELECT * FROM card WHERE note_id = ?")
            .bind(create_notes_response_2.notes[0].id)
            .fetch_all(&pool)
            .await
            .unwrap();

        // Verify that the newly created note's cards are not tagged
        let card_tags: Vec<CardTag> = sqlx::query_as(r"SELECT * FROM card_tag WHERE tag_id = ?")
            .bind(filtered_tag_id)
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(card_tags.len(), 1);

        // Rebuild the filtered tag
        let rebuild_res = rebuild_tag(&pool, filtered_tag_id).await;
        assert!(rebuild_res.is_ok());

        // Verify that the newly created note is tagged
        let card_tags: Vec<CardTag> =
            sqlx::query_as(r"SELECT * FROM card_tag WHERE tag_id = ? ORDER BY card_id ASC")
                .bind(filtered_tag_id)
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(card_tags.len(), 2);
        assert_eq!(card_tags[0].card_id, cards[0].id);
        assert_eq!(card_tags[1].card_id, cards_2[0].id);
    }

    #[sqlx::test]
    async fn test_filtered_tag_dependence_catches_case_hierarchy_contains_regex_and_numbers(
        pool: SqlitePool,
    ) {
        for (name, query) in [("Parent:Child", "tag=math"), ("2024", "tag=math")] {
            create_tag(
                &pool,
                CreateTagRequest {
                    name: name.to_string(),
                    description: String::new(),
                    query: Some(query.to_string()),
                    auto_delete: false,
                    reschedule: true,
                },
                false,
            )
            .await
            .unwrap();
        }

        for bad_query in [
            r#"tag="parent:child""#,
            r#"tag="PARENT:CHILD""#,
            "tag=parent",
            "tag~child",
            r#"tag~re:"^Parent:""#,
            r#"tag~re:"(?i)^parent:""#,
            "tag=2024",
        ] {
            let err = verify_filtered_tag_query(&pool, bad_query)
                .await
                .unwrap_err();
            assert!(
                matches!(err, Error::Library(LibraryError::Tag(_))),
                "expected tag dependency error for `{bad_query}`, got {err:?}"
            );
        }

        // Unrelated tag is allowed.
        verify_filtered_tag_query(&pool, "tag=physics")
            .await
            .unwrap();

        // Syntax error preserves LibraryError::Search with span.
        let syntax_err = verify_filtered_tag_query(&pool, "tag=\"unterminated")
            .await
            .unwrap_err();
        assert!(
            matches!(syntax_err, Error::Library(LibraryError::Search { .. })),
            "expected Search error, got {syntax_err:?}"
        );
    }

    #[sqlx::test]
    async fn test_rebuild_tag_preserves_cards_when_query_fails(pool: SqlitePool) {
        let parser = create_parser_helper(&pool, "markdown").await;
        let created = create_notes(
            &pool,
            CreateNotesRequest {
                parser_id: parser.id,
                requests: vec![CreateNoteRequest {
                    data: "Test data {{1}}".to_string(),
                    keywords: vec![],
                    tags: vec!["math".to_string()],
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
        let tag = create_tag(
            &pool,
            CreateTagRequest {
                name: "atomic-rebuild".to_string(),
                description: String::new(),
                query: Some("tag=math".to_string()),
                auto_delete: false,
                reschedule: true,
            },
            false,
        )
        .await
        .unwrap();

        // Simulate a broken query reference (e.g. a referenced note was deleted).
        sqlx::query("UPDATE tag SET query = 'created_at>=note[zzzzz].created_at' WHERE id = ?")
            .bind(tag.id)
            .execute(&pool)
            .await
            .unwrap();

        assert!(rebuild_tag(&pool, tag.id).await.is_err());

        // Existing card_tag must still be intact.
        let card_tags: Vec<CardTag> = sqlx::query_as("SELECT * FROM card_tag WHERE tag_id = ?")
            .bind(tag.id)
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(card_tags.len(), 1);
        let cards: Vec<Card> = sqlx::query_as("SELECT * FROM card WHERE note_id = ?")
            .bind(created.notes[0].id)
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(card_tags[0].card_id, cards[0].id);
    }
}
