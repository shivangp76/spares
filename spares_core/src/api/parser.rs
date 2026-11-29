use chrono::Utc;
use serde_json::to_value;
use sqlx::sqlite::SqlitePool;

use crate::Error;
use crate::LibraryError;
use crate::api::undo::insert_events;
use crate::api::undo::payloads::CreateParserPayload;
use crate::api::undo::payloads::DeleteParserPayload;
use crate::api::undo::payloads::Transition;
use crate::api::undo::payloads::UpdateParserPayload;
use crate::config::read_external_config;
use crate::ids::IdTable;
use crate::ids::next_id_in;
use crate::model::EventType;
use crate::model::NoteId;
use crate::model::Parser;
use crate::notes_vcs;
use crate::parsers::get_all_parsers;
use crate::parsers::syntax::SyntaxExample;
use crate::parsers::syntax::syntax_examples;
use crate::schema::FilterOptions;
use crate::schema::parser::CreateParserRequest;
use crate::schema::parser::ParserResponse;
use crate::schema::parser::UpdateParserRequest;

const PARSERS_DEFAULT_LIMIT: usize = 100;

pub async fn create_parser(
    db: &SqlitePool,
    body: CreateParserRequest,
    log: bool,
) -> Result<ParserResponse, Error> {
    let config = body.config.unwrap_or_else(crate::model::empty_json_object);
    crate::parsers::validate_parser_config(&body.name, &config, &get_all_parsers())?;
    let payload = CreateParserPayload {
        id: None,
        name: body.name,
        config,
    };
    create_parser_event(db, payload, log).await
}

pub async fn create_parser_event(
    db: &SqlitePool,
    payload: CreateParserPayload,
    log: bool,
) -> Result<ParserResponse, Error> {
    let id: i64 = if let Some(id) = payload.id {
        sqlx::query(r"INSERT INTO parser (id, name, config, usn) VALUES (?, ?, ?, -1)")
            .bind(id)
            .bind(&payload.name)
            .bind(&payload.config)
            .execute(db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
        id
    } else {
        let id = next_id_in(db, IdTable::Parser).await?;
        sqlx::query_scalar(
            r"INSERT INTO parser (id, name, config, usn) VALUES (?, ?, ?, -1) RETURNING id",
        )
        .bind(id)
        .bind(&payload.name)
        .bind(&payload.config)
        .fetch_one(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?
    };
    let parser: Parser = sqlx::query_as(r"SELECT * FROM parser WHERE id = ?")
        .bind(id)
        .fetch_one(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;

    let parser_response = ParserResponse::new(&parser);

    // Log event
    if log {
        let payload = CreateParserPayload {
            id: Some(parser.id),
            name: parser.name,
            config: parser.config,
        };
        let _event_id = insert_events(
            db,
            &[(EventType::CreateParser, to_value(&payload).unwrap())],
            Utc::now(),
            None,
        )
        .await?;
    }

    Ok(parser_response)
}

pub async fn get_parser(db: &SqlitePool, id: i64) -> Result<ParserResponse, Error> {
    let parser: Parser = sqlx::query_as(r"SELECT * FROM parser WHERE id = ?")
        .bind(id)
        .fetch_one(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    Ok(ParserResponse::new(&parser))
}

pub(crate) async fn get_parser_name(db: &SqlitePool, id: i64) -> Result<String, Error> {
    let parser_name: String = sqlx::query_scalar(r"SELECT name FROM parser WHERE id = ?")
        .bind(id)
        .fetch_one(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    Ok(parser_name)
}

pub async fn update_parser_event(
    db: &SqlitePool,
    payload: UpdateParserPayload,
    id: i64,
    log: bool,
) -> Result<ParserResponse, Error> {
    let body = UpdateParserRequest {
        name: payload.name.map(|t| t.after),
        config: payload.config.map(|t| t.after),
    };
    update_parser(db, body, id, log).await
}

pub async fn update_parser(
    db: &SqlitePool,
    body: UpdateParserRequest,
    id: i64,
    log: bool,
) -> Result<ParserResponse, Error> {
    // The parser's name is the directory of its notes' files.
    let affected: Vec<NoteId> = if body.name.is_some() {
        sqlx::query_scalar(r"SELECT id FROM note WHERE parser_id = ?")
            .bind(id)
            .fetch_all(db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?
    } else {
        Vec::new()
    };
    let result = update_parser_inner(db, body, id, log).await;
    notes_vcs::reconcile_after(db, affected, "move").await;
    result
}

async fn update_parser_inner(
    db: &SqlitePool,
    body: UpdateParserRequest,
    id: i64,
    log: bool,
) -> Result<ParserResponse, Error> {
    let existing_parser: Parser = sqlx::query_as(r"SELECT * FROM parser WHERE id = ?")
        .bind(id)
        .fetch_one(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    // Update (if empty, use old value)
    let new_name = body
        .name
        .clone()
        .unwrap_or_else(|| existing_parser.name.clone());
    let new_config = body
        .config
        .clone()
        .unwrap_or_else(|| existing_parser.config.clone());
    crate::parsers::validate_parser_config(&new_name, &new_config, &get_all_parsers())?;
    let _update_result = sqlx::query(r"UPDATE parser SET name = ?, config = ? WHERE id = ?")
        .bind(&new_name)
        .bind(&new_config)
        .bind(id)
        .execute(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    let updated_parser: Parser = sqlx::query_as(r"SELECT * FROM parser WHERE id = ?")
        .bind(id)
        .fetch_one(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;

    let parser_response = ParserResponse::new(&updated_parser);

    // Log event
    if log {
        let payload = UpdateParserPayload {
            id,
            name: body.name.map(|_| Transition {
                before: existing_parser.name,
                after: updated_parser.name,
            }),
            config: body.config.map(|_| Transition {
                before: existing_parser.config,
                after: updated_parser.config,
            }),
        };
        let _event_id = insert_events(
            db,
            &[(EventType::UpdateParser, to_value(&payload).unwrap())],
            Utc::now(),
            None,
        )
        .await?;
    }

    Ok(parser_response)
}

/// Deletes the parser `id`. Returns the id of the event logged, to undo it with, if `log`.
pub async fn delete_parser(db: &SqlitePool, id: i64, log: bool) -> Result<Option<i64>, Error> {
    let parser: Parser = sqlx::query_as(r"SELECT * FROM parser WHERE id = ?")
        .bind(id)
        .fetch_one(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    let note_ids: Vec<NoteId> = sqlx::query_scalar(r"SELECT id FROM note WHERE parser_id = ?")
        .bind(id)
        .fetch_all(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    let payload = DeleteParserPayload {
        id: Some(parser.id),
        name: parser.name,
        config: parser.config,
        note_ids,
    };
    delete_parser_event(db, payload, log).await
}

/// Deletes the parser `payload` describes. Returns the id of the event logged, if `log`.
pub async fn delete_parser_event(
    db: &SqlitePool,
    payload: DeleteParserPayload,
    log: bool,
) -> Result<Option<i64>, Error> {
    let id = payload.id.ok_or_else(|| {
        Error::Library(LibraryError::InvalidConfig(
            "DeleteParserPayload missing id".to_string(),
        ))
    })?;
    sqlx::query(r"DELETE FROM parser WHERE id = ?")
        .bind(id)
        .execute(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;

    if !log {
        return Ok(None);
    }
    let event_ids = insert_events(
        db,
        &[(EventType::DeleteParser, to_value(&payload).unwrap())],
        Utc::now(),
        None,
    )
    .await?;
    Ok(event_ids.first().copied())
}

pub async fn list_parsers(
    db: &SqlitePool,
    opts: FilterOptions,
) -> Result<Vec<ParserResponse>, Error> {
    let limit = opts.limit.unwrap_or(PARSERS_DEFAULT_LIMIT);
    let offset = (opts.page.unwrap_or(1).saturating_sub(1)) * limit;

    let items = sqlx::query_as(r"SELECT * FROM parser ORDER by id LIMIT ? OFFSET ?")
        .bind(limit as u32)
        .bind(offset as u32)
        .fetch_all(db)
        .await
        .map_err(|e| Error::Sqlx { source: e })?;
    let responses = items
        .iter()
        .map(ParserResponse::new)
        .collect::<Vec<ParserResponse>>();
    Ok(responses)
}

/// How notes are written for the parser `id`, with the cards each example makes (see
/// [`crate::parsers::syntax`]).
pub async fn get_parser_syntax(db: &SqlitePool, id: i64) -> Result<Vec<SyntaxExample>, Error> {
    let parser = crate::parsers::find_parser_by_id(db, id, &get_all_parsers()).await?;
    let external_config = read_external_config().ok();
    syntax_examples(
        parser.as_ref(),
        external_config.as_ref().map(|c| &c.overlapper),
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub async fn create_parser_helper(pool: &SqlitePool, parser_name: &str) -> ParserResponse {
        let request = CreateParserRequest {
            name: parser_name.to_string(),
            config: None,
        };
        let parser_res = create_parser(pool, request, true).await;
        assert!(parser_res.is_ok());
        let parser = parser_res.unwrap();
        assert_eq!(parser.name, parser_name);
        parser
    }

    #[sqlx::test]
    async fn test_create_parser(pool: SqlitePool) -> () {
        // Create parser
        let parser = create_parser_helper(&pool, "markdown").await;

        // Check database and verify item with id exists
        let parser_res: Result<Parser, sqlx::Error> =
            sqlx::query_as(r"SELECT * FROM parser WHERE id = ?")
                .bind(parser.id)
                .fetch_one(&pool)
                .await;
        assert!(parser_res.is_ok());
        assert_eq!(parser_res.unwrap().name, "markdown");
    }

    #[sqlx::test]
    async fn test_get_parser(pool: SqlitePool) -> () {
        // Create parser
        let request = CreateParserRequest {
            name: "Parser to get".to_string(),
            config: None,
        };
        let parser_res = create_parser(&pool, request, true).await;
        assert!(parser_res.is_ok());
        let parser = parser_res.unwrap();
        assert_eq!(parser.name, "Parser to get");

        // Get parser
        let id = parser.id;
        let parser_res = get_parser(&pool, id).await;
        assert!(parser_res.is_ok());
        let parser = parser_res.unwrap();
        assert_eq!(parser.name, "Parser to get");
    }

    #[sqlx::test]
    async fn test_update_parser(pool: SqlitePool) -> () {
        // Create parser so it can be updated
        let request = CreateParserRequest {
            name: "To be updated".to_string(),
            config: None,
        };
        let parser_res = create_parser(&pool, request, true).await;
        assert!(parser_res.is_ok());
        let parser = parser_res.unwrap();
        assert_eq!(parser.name, "To be updated");

        // Update parser
        let request = UpdateParserRequest {
            name: Some("Updated name".to_string()),
            config: None,
        };
        let id = parser.id;
        let parser_res = update_parser(&pool, request, id, true).await;
        assert!(parser_res.is_ok());
        let parser = parser_res.unwrap();
        assert_eq!(parser.name, "Updated name");

        // Check database and verify item with id has the new property
        let parser_res: Result<Parser, sqlx::Error> =
            sqlx::query_as(r"SELECT * FROM parser WHERE id = ?")
                .bind(parser.id)
                .fetch_one(&pool)
                .await;
        assert!(parser_res.is_ok());
        assert_eq!(parser_res.unwrap().name, "Updated name");

        // Verify original value persists if field is not changed
        // Update parser
        let request = UpdateParserRequest {
            name: None,
            config: None,
        };
        let id = parser.id;
        let parser_res = update_parser(&pool, request, id, true).await;
        assert!(parser_res.is_ok());
        let parser = parser_res.unwrap();
        assert_eq!(parser.name, "Updated name");
    }

    #[sqlx::test]
    async fn test_delete_parser(pool: SqlitePool) -> () {
        // Create parser so it can be deleted
        let request = CreateParserRequest {
            name: "To be deleted".to_string(),
            config: None,
        };
        let parser_res = create_parser(&pool, request, true).await;
        assert!(parser_res.is_ok());
        let parser = parser_res.unwrap();
        assert_eq!(parser.name, "To be deleted");

        // Delete parser
        let delete_res = delete_parser(&pool, parser.id, true).await;
        assert!(delete_res.is_ok());

        // Check database and verify item with id does not exist
        let parser_res: Result<Parser, sqlx::Error> =
            sqlx::query_as(r"SELECT * FROM parser WHERE id = ?")
                .bind(parser.id)
                .fetch_one(&pool)
                .await;
        assert!(parser_res.is_err());
        // Workaround since sqlx::Error does not derive PartialEq
        assert_eq!(
            format!("{:?}", parser_res.unwrap_err()),
            format!("{:?}", sqlx::Error::RowNotFound)
        );
    }

    #[sqlx::test]
    async fn test_list_parsers(pool: SqlitePool) -> () {
        // Create parsers
        let request = CreateParserRequest {
            name: "First parser to list".to_string(),
            config: None,
        };
        let parser_res = create_parser(&pool, request, true).await;
        assert!(parser_res.is_ok());
        let parser = parser_res.unwrap();
        assert_eq!(parser.name, "First parser to list");

        let request = CreateParserRequest {
            name: "Second parser to list".to_string(),
            config: None,
        };
        let parser_res = create_parser(&pool, request, true).await;
        assert!(parser_res.is_ok());
        let parser = parser_res.unwrap();
        assert_eq!(parser.name, "Second parser to list");

        // List parsers
        let parser_res = list_parsers(
            &pool,
            FilterOptions {
                page: None,
                limit: None,
            },
        )
        .await;
        assert!(parser_res.is_ok());
        let parsers = parser_res.unwrap();
        assert_eq!(parsers.len(), 2);
        assert_eq!(parsers.first().unwrap().name, "First parser to list");
        assert_eq!(parsers.last().unwrap().name, "Second parser to list");
    }

    /// Count rows in the event table (for testing that log = true/false is respected).
    async fn event_count(pool: &SqlitePool) -> i64 {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM event")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test]
    async fn parser_create_logs_event_when_log_true(pool: SqlitePool) {
        let n_before = event_count(&pool).await;
        let _ = create_parser(
            &pool,
            CreateParserRequest {
                name: "logged".to_string(),
                config: None,
            },
            true,
        )
        .await
        .unwrap();
        assert_eq!(event_count(&pool).await, n_before + 1);
    }

    #[sqlx::test]
    async fn parser_create_does_not_log_when_log_false(pool: SqlitePool) {
        let n_before = event_count(&pool).await;
        let _ = create_parser(
            &pool,
            CreateParserRequest {
                name: "not_logged".to_string(),
                config: None,
            },
            false,
        )
        .await
        .unwrap();
        assert_eq!(event_count(&pool).await, n_before);
    }

    #[sqlx::test]
    async fn parser_update_logs_event_when_log_true(pool: SqlitePool) {
        let p = create_parser_helper(&pool, "to_update").await;
        let n_before = event_count(&pool).await;
        let _ = update_parser(
            &pool,
            UpdateParserRequest {
                name: Some("updated".to_string()),
                config: None,
            },
            p.id,
            true,
        )
        .await
        .unwrap();
        assert_eq!(event_count(&pool).await, n_before + 1);
    }

    #[sqlx::test]
    async fn parser_update_does_not_log_when_log_false(pool: SqlitePool) {
        let p = create_parser_helper(&pool, "to_update").await;
        let n_before = event_count(&pool).await;
        let _ = update_parser(
            &pool,
            UpdateParserRequest {
                name: None,
                config: None,
            },
            p.id,
            false,
        )
        .await
        .unwrap();
        assert_eq!(event_count(&pool).await, n_before);
    }

    #[sqlx::test]
    async fn parser_delete_logs_event_when_log_true(pool: SqlitePool) {
        let p = create_parser_helper(&pool, "to_delete").await;
        let n_before = event_count(&pool).await;
        delete_parser(&pool, p.id, true).await.unwrap();
        assert_eq!(event_count(&pool).await, n_before + 1);
    }

    #[sqlx::test]
    async fn parser_delete_does_not_log_when_log_false(pool: SqlitePool) {
        let p = create_parser_helper(&pool, "to_delete").await;
        let n_before = event_count(&pool).await;
        delete_parser(&pool, p.id, false).await.unwrap();
        assert_eq!(event_count(&pool).await, n_before);
    }

    #[sqlx::test]
    async fn delete_parser_event_does_not_log_when_log_false(pool: SqlitePool) {
        let p = create_parser_helper(&pool, "for_delete_event").await;
        let n_before = event_count(&pool).await;
        let payload = DeleteParserPayload {
            id: Some(p.id),
            name: p.name.clone(),
            config: p.config.clone(),
            note_ids: vec![],
        };
        delete_parser_event(&pool, payload, false).await.unwrap();
        assert_eq!(
            event_count(&pool).await,
            n_before,
            "apply_event path must not log"
        );
    }

    #[sqlx::test]
    async fn custom_variant_parser_resolves_and_creates_notes(pool: SqlitePool) {
        let custom = create_parser(
            &pool,
            CreateParserRequest {
                name: "markdown-chem".to_string(),
                config: Some(serde_json::json!({ "base": "markdown" })),
            },
            true,
        )
        .await
        .unwrap();
        assert_eq!(custom.config, serde_json::json!({ "base": "markdown" }));

        let resolved =
            crate::parsers::find_parser_in_db(&pool, "markdown-chem", &get_all_parsers())
                .await
                .unwrap();
        assert_eq!(resolved.get_parser_name(), "markdown-chem");
        assert_eq!(resolved.file_extension(), "md");
        assert!(
            resolved
                .template_filepath(crate::parsers::TemplateType::Note)
                .to_string_lossy()
                .contains("markdown-chem/templates/note_template.md")
        );

        // Invalid base parser is rejected.
        assert!(
            create_parser(
                &pool,
                CreateParserRequest {
                    name: "bad-variant".to_string(),
                    config: Some(serde_json::json!({ "base": "nonexistent" })),
                },
                false,
            )
            .await
            .is_err()
        );
    }
}
