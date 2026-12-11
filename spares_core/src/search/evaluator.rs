use std::collections::HashMap;
use std::collections::HashSet;
use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;

use chrono::NaiveDate;
use chrono::Utc;
use futures::TryStreamExt;
use itertools::Itertools;
use log::info;
use miette::Error;
use miette::Report;
use miette::miette;
use sqlx::AssertSqlSafe;
use sqlx::QueryBuilder;
use sqlx::Sqlite;
use sqlx::SqlitePool;
use unicode_normalization::UnicodeNormalization;

use crate::LibraryError;
use crate::api::note_position::in_link_cycle_sql;
use crate::api::note_position::position_sql;
use crate::api::queue::waiting_on_links;
use crate::api::statistics::local_time::Zone;
use crate::config::QueueConfig;
use crate::config::SparesExternalConfig;
use crate::config::read_external_config;
use crate::helpers::get_start_end_local_date;
use crate::model::Card;
use crate::model::CardId;
use crate::model::NEW_CARD_STATE;
use crate::model::NoteId;
use crate::model::ReviewLogKind;
use crate::model::StateId;
use crate::parsers::cloze_contexts;
use crate::parsers::get_all_parsers;
use crate::schedulers::all_states;
use crate::schedulers::card_retrievability_sql;
use crate::schedulers::lapse_sql;
use crate::search::Atom;
use crate::search::Op;
use crate::search::QueryReturnItemType;
use crate::search::RelativeDate;
use crate::search::Span;
use crate::search::TokenTree;
use crate::search::error_span;
use crate::search::label_error;
use crate::search::lexer::is_quote;
use crate::search::parser::ParsedDate;
use crate::search::parser::Parser;
use crate::search::parser::parse_date;
use crate::search::relative_date::Anchor;
use crate::search::relative_date::local_day_start_sql;
use crate::search::relative_date::local_month_start_sql;
use crate::search::render_error;

/// Compiles a `regex::Regex` (matching SQLite's `REGEXP` engine) with a bounded cache so
/// long-running servers cannot grow unbounded memory from user queries.
fn compile_search_regex(pattern: &str) -> Result<Arc<regex::Regex>, regex::Error> {
    const MAX_CACHED_REGEXES: usize = 512;
    type Cache = Mutex<HashMap<String, Arc<regex::Regex>>>;
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = cache.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(re) = map.get(pattern) {
        return Ok(Arc::clone(re));
    }
    let re = Arc::new(regex::Regex::new(pattern)?);
    if map.len() >= MAX_CACHED_REGEXES {
        map.clear();
    }
    map.insert(pattern.to_string(), Arc::clone(&re));
    Ok(re)
}

pub(crate) struct Evaluator<'de> {
    query: &'de str,
    parser: Parser<'de>,
    /// Extra SQL condition that every result must satisfy. It is applied inside each limited `or`
    /// branch *before* that branch's LIMIT, so limits count only in-scope items.
    scope: Option<String>,
    /// Optional primary sort prepended ahead of the query's own `sort_by_*`, e.g. from clicking a
    /// table column header in the web app.
    extra_sort: Option<(String, bool)>,
    /// See [`Evaluator::ranked`].
    rank_cards: bool,
}

impl<'de> Evaluator<'de> {
    pub(crate) fn new(input: &'de str) -> Self {
        Self {
            query: input,
            parser: Parser::new(input),
            scope: None,
            extra_sort: None,
            rank_cards: false,
        }
    }

    /// Orders cards found by words by how relevant their notes are, as notes always are, when the
    /// query has no sort. It is for showing results: reviews and other uses keep the review order.
    /// Cards found with `c.cloze` aren't ranked, since each part of the query runs on its own.
    pub(crate) fn ranked(mut self) -> Self {
        self.rank_cards = true;
        self
    }

    /// Restricts results to items matching `scope`, a raw SQL condition over the `c`/`n` aliases.
    pub(crate) fn with_scope(mut self, scope: String) -> Self {
        self.scope = Some(scope);
        self
    }

    /// Prepends a primary sort (field name, descending) ahead of any sort written in the query.
    pub(crate) fn with_sort(mut self, field: String, descending: bool) -> Self {
        self.extra_sort = Some((field, descending));
        self
    }

    #[cfg(test)]
    fn evaluate(self, internal_output_type: EvaluatorReturnItemType) -> Result<String, Report> {
        let token_tree = self.parser.parse_expression()?;
        Self::build_query_from_tree(
            &token_tree,
            internal_output_type,
            false,
            self.scope.as_deref(),
            self.extra_sort.as_ref().map(|(f, d)| (f.as_str(), *d)),
            self.rank_cards,
        )
    }

    fn build_query_from_tree(
        token_tree: &TokenTree,
        internal_output_type: EvaluatorReturnItemType,
        needs_parser: bool,
        scope: Option<&str>,
        extra_sort: Option<(&str, bool)>,
        rank_cards: bool,
    ) -> Result<String, Report> {
        let mut context = EvaluationContext::new(internal_output_type, scope.map(str::to_string));
        context.root_context = true;
        if needs_parser {
            context.table_requirements.needs_parser = true;
        }
        if let Some((field_name, descending)) = extra_sort {
            apply_sort_field(field_name, descending, &mut context)?;
        }
        token_tree.evaluate(&mut context)?;
        // Notes found by words come in order of relevance, unless the query sorts them, and so do
        // cards when asked, with the usual order for ties.
        let ranks = match internal_output_type {
            EvaluatorReturnItemType::Notes | EvaluatorReturnItemType::NoteIds => true,
            EvaluatorReturnItemType::Cards | EvaluatorReturnItemType::CardIds => rank_cards,
        };
        if ranks
            && context.order_by.is_empty()
            && let Some(words) = relevance_match(token_tree)
        {
            context.relevance_match = Some(words);
            context.order_by.push(RELEVANCE_ORDER.to_string());
            context.order_by.extend(
                default_order(internal_output_type)
                    .iter()
                    .map(ToString::to_string),
            );
        }
        if let Some(scope) = scope {
            // Scoping card fields requires the card table even for note output.
            context.table_requirements.needs_card = true;
            context.add_where_clause(format!("({scope})"));
        }
        context.complete_order_by(internal_output_type);
        Ok(context.build_query(internal_output_type))
    }

    pub(crate) async fn get_note_ids(self, db: &SqlitePool) -> Result<Vec<NoteId>, crate::Error> {
        let query = self.query;
        let token_tree = self
            .parser
            .parse_expression()
            .map_err(search_error(query))?;
        check_references_exist(query, &token_tree, db).await?;
        ensure_positions_if_read(
            &token_tree,
            self.extra_sort.as_ref().map(|(f, _)| f.as_str()),
            db,
        )
        .await?;

        if has_cloze_field(&token_tree) {
            return Self::get_cloze_note_ids(
                &token_tree,
                query,
                self.scope.as_deref(),
                self.extra_sort.as_ref().map(|(f, d)| (f.as_str(), *d)),
                db,
            )
            .await;
        }

        let query_str = Self::build_query_from_tree(
            &token_tree,
            EvaluatorReturnItemType::NoteIds,
            false,
            self.scope.as_deref(),
            self.extra_sort.as_ref().map(|(f, d)| (f.as_str(), *d)),
            self.rank_cards,
        )
        .map_err(search_error(query))?;
        info!("{}", query_str);
        let note_ids: Vec<NoteId> = sqlx::query_scalar(AssertSqlSafe(query_str))
            .fetch_all(db)
            .await
            .map_err(|e| crate::Error::Sqlx { source: e })?;
        Ok(note_ids)
    }

    pub(crate) async fn get_cards(
        self,
        db: &SqlitePool,
    ) -> Result<Vec<(Card, String)>, crate::Error> {
        #[derive(sqlx::FromRow)]
        struct EnrichedCard {
            #[sqlx(flatten)]
            card: Card,
            #[sqlx(rename = "name")]
            parser_name: String,
        }
        let query = self.query;

        let token_tree = self
            .parser
            .parse_expression()
            .map_err(search_error(query))?;
        check_references_exist(query, &token_tree, db).await?;
        ensure_positions_if_read(
            &token_tree,
            self.extra_sort.as_ref().map(|(f, _)| f.as_str()),
            db,
        )
        .await?;

        if has_cloze_field(&token_tree) {
            return Self::get_cloze_cards(
                &token_tree,
                query,
                self.scope.as_deref(),
                self.extra_sort.as_ref().map(|(f, d)| (f.as_str(), *d)),
                db,
            )
            .await;
        }

        let query_str = Self::build_query_from_tree(
            &token_tree,
            EvaluatorReturnItemType::Cards,
            true,
            self.scope.as_deref(),
            self.extra_sort.as_ref().map(|(f, d)| (f.as_str(), *d)),
            self.rank_cards,
        )
        .map_err(search_error(query))?;
        info!("{}", query_str);
        let enriched_cards: Vec<EnrichedCard> = sqlx::query_as(AssertSqlSafe(query_str))
            .fetch_all(db)
            .await
            .map_err(|e| crate::Error::Sqlx { source: e })?;
        let result = enriched_cards
            .into_iter()
            .map(|x| (x.card, x.parser_name))
            .collect::<Vec<_>>();
        Ok(result)
    }

    /// The parsed query and the SQL that runs it, as `spares note search --explain` prints them.
    pub(crate) fn explain(
        self,
        output_type: EvaluatorReturnItemType,
    ) -> Result<String, crate::Error> {
        let to_error = search_error(self.query);
        let token_tree = self.parser.parse_expression().map_err(&to_error)?;
        let needs_parser = matches!(
            output_type,
            EvaluatorReturnItemType::Notes | EvaluatorReturnItemType::Cards
        );
        let extra_sort = self.extra_sort.as_ref().map(|(f, d)| (f.as_str(), *d));
        let sql = |tree: &TokenTree, item_type: EvaluatorReturnItemType| {
            Self::build_query_from_tree(
                tree,
                item_type,
                needs_parser,
                self.scope.as_deref(),
                extra_sort,
                self.rank_cards,
            )
            .map(|sql| format_sql(&sql))
            .map_err(&to_error)
        };
        let mut out = format!("Parsed:\n{token_tree}\n\nSQL:\n");
        if has_cloze_field(&token_tree) {
            // Validate the full query first (catches invalid regexes, sorts, limits, etc.).
            let _ = sql(&token_tree, output_type)?;
            let is_notes = matches!(
                output_type,
                EvaluatorReturnItemType::Notes | EvaluatorReturnItemType::NoteIds
            );
            let item_label = if is_notes { "notes" } else { "cards" };
            let _ = writeln!(
                out,
                "`c.cloze` is matched after the database query, so each of these runs on its own and \
                 the {item_label} they find are combined:"
            );
            let (without_limit, _) = strip_top_level_limit(&token_tree);
            for disjunct in to_dnf(push_cloze_negations(without_limit, false)).map_err(|msg| {
                crate::Error::Library(crate::LibraryError::Search {
                    message: msg,
                    span: None,
                    query_field: None,
                })
            })? {
                let _ = write!(
                    out,
                    "\n{}\n",
                    sql(&disjunct, EvaluatorReturnItemType::Cards)?
                );
            }
        } else {
            out.push_str(&sql(&token_tree, output_type)?);
            out.push('\n');
        }
        Ok(out)
    }

    /// The sort the query asks for with `sort_by_asc` and `sort_by_desc` outside any limited
    /// group, as `ORDER BY` terms (`"<expr> ASC"` or `"<expr> DESC"`) over the `c`, `n` and `p`
    /// aliases, most significant first. A sort inside a limited group, like the one in
    /// `(tag=a sort_by_asc=c.due limit=5)`, only picks the cards that group keeps, so it is left
    /// out.
    pub(crate) fn card_order_by(self) -> Result<Vec<String>, crate::Error> {
        let to_error = search_error(self.query);
        let token_tree = self.parser.parse_expression().map_err(&to_error)?;
        let mut context = EvaluationContext::new(EvaluatorReturnItemType::CardIds, None);
        context.root_context = true;
        token_tree.evaluate(&mut context).map_err(to_error)?;
        Ok(context.order_by)
    }

    /// Count the complete search (including its own limits), returning only the requested
    /// window to the caller. Cloze matching needs parsed note text and runs in Rust.
    pub(crate) async fn page_ids(
        self,
        db: &SqlitePool,
        item: QueryReturnItemType,
        offset: usize,
        limit: usize,
    ) -> Result<(usize, Vec<i64>), crate::Error> {
        let tree = self
            .parser
            .parse_expression()
            .map_err(search_error(self.query))?;
        check_references_exist(self.query, &tree, db).await?;
        ensure_positions_if_read(&tree, self.extra_sort.as_ref().map(|(f, _)| f.as_str()), db)
            .await?;
        let extra_sort = self.extra_sort.as_ref().map(|(f, d)| (f.as_str(), *d));
        let output = match item {
            QueryReturnItemType::Cards if has_cloze_field(&tree) => {
                let ids = Self::get_cloze_card_ids(
                    &tree,
                    self.query,
                    self.scope.as_deref(),
                    extra_sort,
                    db,
                )
                .await?;
                let total = ids.len();
                let page = ids.into_iter().skip(offset).take(limit).collect();
                return Ok((total, page));
            }
            QueryReturnItemType::Notes if has_cloze_field(&tree) => {
                let ids = Self::get_cloze_note_ids(
                    &tree,
                    self.query,
                    self.scope.as_deref(),
                    extra_sort,
                    db,
                )
                .await?;
                let total = ids.len();
                let page = ids
                    .into_iter()
                    .skip(offset)
                    .take(limit)
                    .map(NoteId::packed)
                    .collect();
                return Ok((total, page));
            }
            QueryReturnItemType::Cards => EvaluatorReturnItemType::CardIds,
            QueryReturnItemType::Notes => EvaluatorReturnItemType::NoteIds,
        };
        let sql = Self::build_query_from_tree(
            &tree,
            output,
            false,
            self.scope.as_deref(),
            extra_sort,
            self.rank_cards,
        )
        .map_err(search_error(self.query))?;
        let error = |source| crate::Error::Sqlx { source };
        let mut tx = db.begin().await.map_err(error)?;
        let total: i64 = sqlx::query_scalar(AssertSqlSafe(format!("SELECT COUNT(*) FROM ({sql})")))
            .fetch_one(&mut *tx)
            .await
            .map_err(error)?;
        let total = usize::try_from(total).unwrap_or(0);
        let ids = if offset < total {
            sqlx::query_scalar(AssertSqlSafe(format!(
                "SELECT id FROM ({sql}) LIMIT ? OFFSET ?"
            )))
            .bind(i64::try_from(limit).unwrap_or(i64::MAX))
            .bind(i64::try_from(offset).unwrap_or(i64::MAX))
            .fetch_all(&mut *tx)
            .await
            .map_err(error)?
        } else {
            Vec::new()
        };
        tx.commit().await.map_err(error)?;
        Ok((total, ids))
    }

    pub(crate) async fn get_card_ids(self, db: &SqlitePool) -> Result<Vec<CardId>, crate::Error> {
        let query = self.query;
        let token_tree = self
            .parser
            .parse_expression()
            .map_err(search_error(query))?;
        check_references_exist(query, &token_tree, db).await?;
        ensure_positions_if_read(
            &token_tree,
            self.extra_sort.as_ref().map(|(f, _)| f.as_str()),
            db,
        )
        .await?;

        if has_cloze_field(&token_tree) {
            return Self::get_cloze_card_ids(
                &token_tree,
                query,
                self.scope.as_deref(),
                self.extra_sort.as_ref().map(|(f, d)| (f.as_str(), *d)),
                db,
            )
            .await;
        }

        let query_str = Self::build_query_from_tree(
            &token_tree,
            EvaluatorReturnItemType::CardIds,
            false,
            self.scope.as_deref(),
            self.extra_sort.as_ref().map(|(f, d)| (f.as_str(), *d)),
            self.rank_cards,
        )
        .map_err(search_error(query))?;
        info!("{}", query_str);
        let card_ids: Vec<CardId> = sqlx::query_scalar(AssertSqlSafe(query_str))
            .fetch_all(db)
            .await
            .map_err(|e| crate::Error::Sqlx { source: e })?;
        Ok(card_ids)
    }

    /// The SQL selecting the ids of the cards matching the query, to run inside another query,
    /// as a [preset](crate::config::QueuePreset)'s query runs inside the queue's. `config` is
    /// used for the fields that read it, like `c.waiting_on_links` or `today`, so this can run
    /// while the config is being read. The query can't sort, limit or use `c.cloze`, since none of
    /// them can be done inside another query.
    pub(crate) fn card_ids_sql(self, config: &SparesExternalConfig) -> Result<String, String> {
        let query = self.query;
        let token_tree = self
            .parser
            .parse_expression()
            .map_err(|e| render_error(query, &e))?;
        if tree_has_modifier(&token_tree) {
            return Err("it can't sort or limit".to_string());
        }
        if has_cloze_field(&token_tree) {
            return Err(
                "it can't use `c.cloze`, which is matched after the database query".to_string(),
            );
        }
        let mut context = EvaluationContext::new(EvaluatorReturnItemType::CardIds, None);
        context.root_context = true;
        context.config = Arc::new(OnceLock::from(Ok(config.clone())));
        token_tree
            .evaluate(&mut context)
            .map_err(|e| render_error(query, &e))?;
        Ok(context.build_query(EvaluatorReturnItemType::CardIds))
    }

    /// Evaluates a query containing `c.cloze` for card output, respecting negation, `=`, global
    /// ordering across `or` branches, and top-level `limit` (applied after cloze filtering).
    async fn get_cloze_cards(
        token_tree: &TokenTree<'_>,
        query: &str,
        scope: Option<&str>,
        extra_sort: Option<(&str, bool)>,
        db: &SqlitePool,
    ) -> Result<Vec<(Card, String)>, crate::Error> {
        #[derive(sqlx::FromRow)]
        struct EnrichedCard {
            #[sqlx(flatten)]
            card: Card,
            #[sqlx(rename = "name")]
            parser_name: String,
        }
        let (matched_ids, outer_ctx) =
            Self::eval_cloze_card_ids(token_tree, query, scope, extra_sort, db).await?;
        if matched_ids.is_empty() {
            return Ok(Vec::new());
        }
        let ids_sql = matched_ids.iter().map(i64::to_string).join(", ");
        let mut order_ctx = outer_ctx;
        order_ctx.table_requirements.needs_parser = true;
        order_ctx.table_requirements.needs_note_data = false;
        order_ctx.where_clauses = vec![format!("c.id IN ({ids_sql})")];
        order_ctx.complete_order_by(EvaluatorReturnItemType::Cards);
        let sql = order_ctx.build_query(EvaluatorReturnItemType::Cards);
        let rows: Vec<EnrichedCard> = sqlx::query_as(AssertSqlSafe(sql))
            .fetch_all(db)
            .await
            .map_err(|e| crate::Error::Sqlx { source: e })?;
        Ok(rows.into_iter().map(|r| (r.card, r.parser_name)).collect())
    }

    /// Evaluates a query containing `c.cloze` for card IDs.
    async fn get_cloze_card_ids(
        token_tree: &TokenTree<'_>,
        query: &str,
        scope: Option<&str>,
        extra_sort: Option<(&str, bool)>,
        db: &SqlitePool,
    ) -> Result<Vec<CardId>, crate::Error> {
        let (matched_ids, outer_ctx) =
            Self::eval_cloze_card_ids(token_tree, query, scope, extra_sort, db).await?;
        if matched_ids.is_empty() {
            return Ok(Vec::new());
        }
        let ids_sql = matched_ids.iter().map(i64::to_string).join(", ");
        let mut order_ctx = outer_ctx;
        order_ctx.table_requirements.needs_note_data = false;
        order_ctx.where_clauses = vec![format!("c.id IN ({ids_sql})")];
        order_ctx.complete_order_by(EvaluatorReturnItemType::CardIds);
        let sql = order_ctx.build_query(EvaluatorReturnItemType::CardIds);
        sqlx::query_scalar(AssertSqlSafe(sql))
            .fetch_all(db)
            .await
            .map_err(|e| crate::Error::Sqlx { source: e })
    }

    /// Evaluates a query containing `c.cloze` for note IDs.
    ///
    /// A note matches a disjunct if:
    /// - when the disjunct has any positive `c.cloze` condition, at least one card of the note
    ///   satisfies the disjunct (including its cloze conditions), OR
    /// - when the disjunct has only negated `c.cloze` conditions (e.g. `-c.cloze~Paris`), the note
    ///   satisfies the non-cloze SQL conditions and NO card of the note matches the forbidden
    ///   cloze pattern(s).
    async fn get_cloze_note_ids(
        token_tree: &TokenTree<'_>,
        query: &str,
        scope: Option<&str>,
        extra_sort: Option<(&str, bool)>,
        db: &SqlitePool,
    ) -> Result<Vec<NoteId>, crate::Error> {
        // Validate the whole tree first and capture top-level ordering & limit.
        let mut outer_ctx =
            EvaluationContext::new(EvaluatorReturnItemType::NoteIds, scope.map(str::to_string));
        outer_ctx.root_context = true;
        if let Some((field_name, descending)) = extra_sort {
            apply_sort_field(field_name, descending, &mut outer_ctx)
                .map_err(search_error(query))?;
        }
        token_tree
            .evaluate(&mut outer_ctx)
            .map_err(search_error(query))?;
        if let Some(words) = relevance_match(token_tree)
            && outer_ctx.order_by.is_empty()
        {
            outer_ctx.relevance_match = Some(words);
            outer_ctx.order_by.push(RELEVANCE_ORDER.to_string());
            outer_ctx.order_by.extend(
                default_order(EvaluatorReturnItemType::NoteIds)
                    .iter()
                    .map(ToString::to_string),
            );
        }

        let (without_limit, _) = strip_top_level_limit(token_tree);
        let disjuncts = to_dnf(push_cloze_negations(without_limit, false)).map_err(|msg| {
            crate::Error::Library(crate::LibraryError::Search {
                message: msg,
                span: None,
                query_field: None,
            })
        })?;
        let all_parsers = get_all_parsers();
        let parser_variants = crate::parsers::load_parser_variants(db).await?;
        let error = |source| crate::Error::Sqlx { source };
        let mut tx = db.begin().await.map_err(error)?;
        let mut matched_note_ids: HashSet<NoteId> = HashSet::new();

        let mut contexts = HashMap::new();
        for disjunct in &disjuncts {
            let conditions = extract_cloze_conditions(disjunct).map_err(search_error(query))?;
            let build_sql = |output, include_note_data| {
                Self::build_query_from_tree(disjunct, output, include_note_data, scope, None, false)
                    .map_err(search_error(query))
            };
            if conditions.is_empty() {
                let sql = build_sql(EvaluatorReturnItemType::NoteIds, false)?;
                let ids: Vec<NoteId> = sqlx::query_scalar(AssertSqlSafe(sql))
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(error)?;
                matched_note_ids.extend(ids);
            } else if conditions.iter().any(|c| !c.negated) {
                // At least one card of the note must satisfy this disjunct (SQL + cloze).
                let sql = build_sql(EvaluatorReturnItemType::Cards, true)?;
                collect_positive_cloze_notes(
                    &mut tx,
                    sql,
                    &conditions,
                    &all_parsers,
                    &parser_variants,
                    &mut contexts,
                    &mut matched_note_ids,
                )
                .await?;
            } else {
                // Only negated cloze conditions (e.g. `-c.cloze~Paris`):
                // a note matches iff it passes the non-cloze SQL and NO card of the note violates
                // the negated cloze conditions (including notes with 0 cards).
                let sql = build_sql(EvaluatorReturnItemType::NoteIds, false)?;
                collect_negated_cloze_notes(
                    &mut tx,
                    sql,
                    &conditions,
                    &all_parsers,
                    &parser_variants,
                    &mut contexts,
                    &mut matched_note_ids,
                )
                .await?;
            }
        }
        tx.commit().await.map_err(error)?;

        if matched_note_ids.is_empty() {
            return Ok(Vec::new());
        }
        let ids_sql = matched_note_ids
            .iter()
            .map(|id| id.packed().to_string())
            .join(", ");
        outer_ctx.table_requirements.needs_note_data = false;
        outer_ctx.where_clauses = vec![format!("n.id IN ({ids_sql})")];
        outer_ctx.complete_order_by(EvaluatorReturnItemType::NoteIds);
        let sql = outer_ctx.build_query(EvaluatorReturnItemType::NoteIds);
        sqlx::query_scalar(AssertSqlSafe(sql))
            .fetch_all(db)
            .await
            .map_err(error)
    }

    /// Evaluates a query containing `c.cloze` to the set of matching card IDs (unordered) and the
    /// validated outer `EvaluationContext` carrying the query's top-level `order_by`, `limit`, and
    /// `table_requirements` (for final ordering & limiting).
    async fn eval_cloze_card_ids(
        token_tree: &TokenTree<'_>,
        query: &str,
        scope: Option<&str>,
        extra_sort: Option<(&str, bool)>,
        db: &SqlitePool,
    ) -> Result<(Vec<CardId>, EvaluationContext), crate::Error> {
        #[derive(sqlx::FromRow)]
        struct Candidate {
            id: CardId,
            note_id: NoteId,
            order: u32,
            #[sqlx(rename = "name")]
            parser_name: String,
            #[sqlx(default)]
            note_data: Option<String>,
        }
        // Validate the full tree first and collect outer sort/limit/table requirements.
        let mut outer_ctx =
            EvaluationContext::new(EvaluatorReturnItemType::CardIds, scope.map(str::to_string));
        outer_ctx.root_context = true;
        if let Some((field_name, descending)) = extra_sort {
            apply_sort_field(field_name, descending, &mut outer_ctx)
                .map_err(search_error(query))?;
        }
        token_tree
            .evaluate(&mut outer_ctx)
            .map_err(search_error(query))?;

        let (without_limit, _) = strip_top_level_limit(token_tree);
        let disjuncts = to_dnf(push_cloze_negations(without_limit, false)).map_err(|msg| {
            crate::Error::Library(crate::LibraryError::Search {
                message: msg,
                span: None,
                query_field: None,
            })
        })?;
        let mut seen_ids: HashSet<CardId> = HashSet::new();
        let mut matched_ids: Vec<CardId> = Vec::new();
        let mut contexts = HashMap::new();
        let all_parsers = get_all_parsers();
        let parser_variants = crate::parsers::load_parser_variants(db).await?;
        let error = |source| crate::Error::Sqlx { source };
        let mut tx = db.begin().await.map_err(error)?;
        for disjunct in &disjuncts {
            let conditions = extract_cloze_conditions(disjunct).map_err(search_error(query))?;
            let sql = Self::build_query_from_tree(
                disjunct,
                EvaluatorReturnItemType::Cards,
                true,
                scope,
                None,
                false,
            )
            .map_err(search_error(query))?;
            info!("{}", sql);
            let mut candidates = sqlx::query_as::<_, Candidate>(AssertSqlSafe(sql)).fetch(&mut *tx);
            while let Some(candidate) = candidates.try_next().await.map_err(error)? {
                if seen_ids.contains(&candidate.id) {
                    continue;
                }
                if !conditions.is_empty()
                    && !card_matches_cloze(
                        candidate.note_id,
                        candidate.order,
                        &candidate.parser_name,
                        candidate.note_data.as_deref(),
                        &conditions,
                        &all_parsers,
                        &parser_variants,
                        &mut contexts,
                    )?
                {
                    continue;
                }
                seen_ids.insert(candidate.id);
                matched_ids.push(candidate.id);
            }
        }
        tx.commit().await.map_err(error)?;
        Ok((matched_ids, outer_ctx))
    }
}

#[derive(sqlx::FromRow)]
struct ClozeCardCandidate {
    note_id: NoteId,
    order: u32,
    #[sqlx(rename = "name")]
    parser_name: String,
    #[sqlx(default)]
    note_data: Option<String>,
}

async fn collect_positive_cloze_notes(
    conn: &mut sqlx::SqliteConnection,
    sql: String,
    conditions: &[ClozeCondition],
    all_parsers: &[fn() -> Box<dyn crate::parsers::Parseable>],
    parser_variants: &HashMap<String, String>,
    contexts: &mut HashMap<NoteId, crate::parsers::ClozeContexts>,
    matched_note_ids: &mut HashSet<NoteId>,
) -> Result<(), crate::Error> {
    let error = |source| crate::Error::Sqlx { source };
    let mut candidates = sqlx::query_as::<_, ClozeCardCandidate>(AssertSqlSafe(sql)).fetch(conn);
    while let Some(candidate) = candidates.try_next().await.map_err(error)? {
        if matched_note_ids.contains(&candidate.note_id) {
            continue;
        }
        if card_matches_cloze(
            candidate.note_id,
            candidate.order,
            &candidate.parser_name,
            candidate.note_data.as_deref(),
            conditions,
            all_parsers,
            parser_variants,
            contexts,
        )? {
            matched_note_ids.insert(candidate.note_id);
        }
    }
    Ok(())
}

async fn collect_negated_cloze_notes(
    conn: &mut sqlx::SqliteConnection,
    sql: String,
    conditions: &[ClozeCondition],
    all_parsers: &[fn() -> Box<dyn crate::parsers::Parseable>],
    parser_variants: &HashMap<String, String>,
    contexts: &mut HashMap<NoteId, crate::parsers::ClozeContexts>,
    matched_note_ids: &mut HashSet<NoteId>,
) -> Result<(), crate::Error> {
    let error = |source| crate::Error::Sqlx { source };
    let note_ids: Vec<NoteId> = sqlx::query_scalar(AssertSqlSafe(sql))
        .fetch_all(&mut *conn)
        .await
        .map_err(error)?;
    if note_ids.is_empty() {
        return Ok(());
    }
    let ids_sql = note_ids.iter().map(|id| id.packed().to_string()).join(", ");
    let cards_sql = format!(
        "SELECT c.id, c.note_id, c.\"order\", p.name, n.data AS note_data \
         FROM card c JOIN note n ON n.id = c.note_id JOIN parser p ON n.parser_id = p.id \
         WHERE c.note_id IN ({ids_sql})"
    );
    let mut disallowed_notes: HashSet<NoteId> = HashSet::new();
    let mut candidates =
        sqlx::query_as::<_, ClozeCardCandidate>(AssertSqlSafe(cards_sql)).fetch(conn);
    while let Some(candidate) = candidates.try_next().await.map_err(error)? {
        if disallowed_notes.contains(&candidate.note_id) {
            continue;
        }
        // If any card fails the negated conditions (i.e. matches a forbidden pattern),
        // exclude the whole note.
        if !card_matches_cloze(
            candidate.note_id,
            candidate.order,
            &candidate.parser_name,
            candidate.note_data.as_deref(),
            conditions,
            all_parsers,
            parser_variants,
            contexts,
        )? {
            disallowed_notes.insert(candidate.note_id);
        }
    }
    for id in note_ids {
        if !disallowed_notes.contains(&id) {
            matched_note_ids.insert(id);
        }
    }
    Ok(())
}

/// Checks whether a candidate card satisfies all `conditions` (both positive and negated).
#[allow(clippy::too_many_arguments)]
fn card_matches_cloze(
    note_id: NoteId,
    card_order: u32,
    parser_name: &str,
    note_data: Option<&str>,
    conditions: &[ClozeCondition],
    all_parsers: &[fn() -> Box<dyn crate::parsers::Parseable>],
    parser_variants: &HashMap<String, String>,
    contexts: &mut HashMap<NoteId, crate::parsers::ClozeContexts>,
) -> Result<bool, crate::Error> {
    let Some(data) = note_data else {
        return Ok(conditions.iter().all(|c| c.negated));
    };
    let cloze_text = if card_order == 0 {
        None
    } else {
        let context = match contexts.entry(note_id) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let parser = crate::parsers::resolve_parser_with_variants(
                    parser_name,
                    parser_variants,
                    all_parsers,
                )?;
                entry.insert(cloze_contexts(parser.as_ref(), data).map_err(crate::Error::Library)?)
            }
        };
        context.get(card_order).map(|range| &data[range])
    };
    Ok(conditions.iter().all(|cond| match cloze_text {
        Some(text) => cond.matches(text),
        None => cond.negated,
    }))
}

/// Converts an error in `query` to the error returned for a search.
fn search_error(query: &str) -> impl Fn(Report) -> crate::Error + '_ {
    move |e| {
        // Errors found while evaluating mark a place but leave the query's text to this.
        let e = if e.source_code().is_none() {
            e.with_source_code(query.to_string())
        } else {
            e
        };
        crate::Error::Library(LibraryError::Search {
            message: render_error(query, &e),
            span: error_span(query, &e),
            query_field: None,
        })
    }
}

/// `sql` with each clause of the outermost query on its own line, for reading. Subqueries and
/// strings are left as they are.
fn format_sql(sql: &str) -> String {
    const CLAUSES: [&str; 5] = [" FROM ", " LEFT JOIN ", " WHERE ", " ORDER BY ", " LIMIT "];
    let mut out = String::with_capacity(sql.len());
    let mut depth = 0_usize;
    let mut in_string = false;
    for (i, c) in sql.char_indices() {
        match c {
            '\'' => in_string = !in_string,
            '(' if !in_string => depth += 1,
            ')' if !in_string => depth = depth.saturating_sub(1),
            ' ' if !in_string
                && depth == 0
                && CLAUSES.iter().any(|clause| sql[i..].starts_with(clause)) =>
            {
                out.push('\n');
                continue;
            }
            _ => {}
        }
        out.push(c);
    }
    out
}

/// `s` as an SQL string literal.
fn sql_string(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// `s` with the `LIKE` wildcards `%` and `_` escaped, to be matched literally by
/// [`like_pattern`].
fn escape_like(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// A `LIKE` pattern for `pattern`, whose literal `%`, `_` and `\` are escaped by [`escape_like`].
fn like_pattern(pattern: &str) -> String {
    if pattern.contains('\\') {
        format!("{} ESCAPE '\\'", sql_string(pattern))
    } else {
        sql_string(pattern)
    }
}

/// The names of the card states, as in `c.state=review`, lowercase, with the state each stands
/// for: every scheduler's (see [`SrsScheduler::get_states`]), each name once.
///
/// [`SrsScheduler::get_states`]: crate::schedulers::SrsScheduler::get_states
fn card_states() -> Vec<(String, StateId)> {
    all_states()
        .iter()
        .map(|state| (state.name.to_lowercase(), state.id))
        .unique_by(|(name, _)| name.clone())
        .collect()
}

fn card_state_from_name(name: &str) -> Option<StateId> {
    card_states()
        .into_iter()
        .find(|(state_name, _)| state_name.eq_ignore_ascii_case(name))
        .map(|(_, state)| state)
}

/// The card states for errors, like `` `new` (0), `learning` (1), ... ``.
fn card_state_names() -> String {
    let names = card_states()
        .iter()
        .map(|(name, state)| format!("`{name}` ({state})"))
        .collect::<Vec<_>>();
    match names.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// Whether `name` is a boolean field like `c.suspended`, which on its own means it is true.
pub(crate) fn is_boolean_field(name: &str) -> bool {
    Field::from_str(name).is_ok_and(|field| field.get_field_type() == FieldType::Boolean)
}

#[derive(Debug, Clone, PartialEq)]
enum Field {
    Note(NoteField),
    Card(CardField),
    SortAsc(String),
    SortDesc(String),
    Limit,
}

impl Default for Field {
    fn default() -> Self {
        Self::Note(NoteField::default())
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
enum NoteField {
    Id,
    #[default]
    Data,
    CreatedAt,
    UpdatedAt,
    ParserName,
    Tag,
    Keyword,
    CustomData(String),
    LinkedToNote,
    LinkedToKeyword,
    LinkedFromNote,
    /// Which way a link in the note points, by the name its `rel:` gives it (see
    /// [`crate::model::LinkRelation`]), as in `link_relation=dependent`
    LinkRelation,
    /// The notes reached by following links from a note, step after step, as in
    /// `prerequisite_of=(tag=spdes)`: what those notes build on. See [`evaluate_link_walk`].
    PrerequisiteOf,
    /// The notes that reach a note by following links, as in `dependent_of=(tag=measure-theory)`:
    /// what builds on those notes. See [`evaluate_link_walk`].
    DependentOf,
    /// The note's place in the order notes are learned in, from 0 (see
    /// [`crate::api::note_position`]), as in `sort_by_asc=position`
    Position,
    /// Whether the note is in a loop of links (see [`crate::api::note_position`])
    InLinkCycle,
}

#[derive(Debug, Clone, PartialEq)]
enum CardField {
    Id,
    CreatedAt,
    UpdatedAt,
    Due,
    Stability,
    Difficulty,
    DesiredRetention,
    // SpecialState,
    Suspended,
    UserBuried,
    SchedulerBuried,
    WaitingOnLinks,
    Leech,
    State,
    Flag,
    CustomData(String),
    /// A rating, in reviews at the time written in brackets, like the `>=today-7d` of
    /// `c.rated[>=today-7d]`, if there is one.
    Rated(Option<String>),
    /// Whether the card was postponed, at the time written in brackets if there is one, like the
    /// `today` of `c.postponed[today]`.
    Postponed(Option<String>),
    Reviewed,
    Reps,
    Lapses,
    Interval,
    /// How likely the card is to be recalled, now, or at the time written in brackets, like the
    /// `2027-05-01` of `c.retrievability[2027-05-01]`, as SQL for its Unix time.
    Retrievability(Option<String>),
    /// When a review in `review_log rl` was, for the brackets of `c.rated[…]`. It can't be
    /// written in a query.
    ReviewedAt,
    Count,
    Cloze,
    /// Whether the card is one of a goal's (`[goals.<name>]`), or of one of its parts, as in
    /// `goal=may-exam` or `goal="may-exam/prob 1"`. See [`goal_condition`].
    Goal,
}

/// A field as written in a query, with an example and what it matches. Every field is here, so
/// errors and `spares note search --fields` list them from this table, and the tests check that
/// each one parses.
pub(crate) struct FieldDoc {
    pub(crate) name: &'static str,
    pub(crate) example: &'static str,
    pub(crate) about: &'static str,
}

const fn doc(name: &'static str, example: &'static str, about: &'static str) -> FieldDoc {
    FieldDoc {
        name,
        example,
        about,
    }
}

#[rustfmt::skip]
pub(crate) const FIELDS: [FieldDoc; 44] = [
    doc("id", "id=gir", "The note's id"),
    doc("data", "data~verb", "The note's text, which a word on its own searches"),
    doc("created_at", "created_at>=today-7d", "When the note was created"),
    doc("updated_at", "updated_at>=now-12h", "When the note was last changed"),
    doc("parser_name", "parser_name=markdown", "The parser the note is written for"),
    doc("tag", "tag=spanish", "A tag of the note or card, including its descendants"),
    doc("keyword", "keyword=\"Irregular verbs\"", "A keyword of the note"),
    doc("custom_data", "custom_data.key=1", "A value in the note's custom data"),
    doc("linked_to_note", "linked_to_note=gir", "A note the note links to"),
    doc("linked_to_keyword", "linked_to_keyword=\"Irregular verbs\"", "A keyword the note links to"),
    doc("linked_from_note", "linked_from_note=gir", "A note that links to the note"),
    doc("link_relation", "link_relation=dependent", "Which way a link in the note points: prerequisite, dependent or related"),
    doc("prerequisite_of", "prerequisite_of=(tag=spdes depth<=2)", "A note the note is reached from by following links to prerequisites, any number of steps"),
    doc("dependent_of", "dependent_of=(tag=measure-theory)", "A note the note reaches by following links to prerequisites, any number of steps"),
    doc("position", "sort_by_asc=position", "The note's place in the order new notes are learned in: by when they were created, with a note's prerequisites first"),
    doc("in_link_cycle", "in_link_cycle", "Whether the note links to notes that link back to it, directly or through others, so that the order can't put each after the notes it builds on"),
    doc("c.id", "c.id=12", "The card's id"),
    doc("c.created_at", "c.created_at>=today", "When the card was created"),
    doc("c.updated_at", "c.updated_at>=today", "When the card was last changed"),
    doc("c.due", "c.due<=today", "When the card is due"),
    doc("c.stability", "c.stability>=30", "The card's stability, in days, as its scheduler keeps it (FSRS's memory stability)"),
    doc("c.difficulty", "c.difficulty>7", "The card's difficulty, as its scheduler keeps it (from 1 to 10 with FSRS)"),
    doc("c.desired_retention", "c.desired_retention=0.9", "The retention the card is scheduled for"),
    doc("c.suspended", "c.suspended", "Whether the card is suspended"),
    doc("c.user_buried", "c.user_buried", "Whether the card was buried by hand"),
    doc("c.scheduler_buried", "c.scheduler_buried", "Whether the card was buried as a sibling"),
    doc("c.waiting_on_links", "c.waiting_on_links", "Whether the card waits for the notes it links to"),
    doc("c.state", "c.state=review", "The card's state, as its scheduler names it: with FSRS, new, learning, review or relearning, and read for a read-only card that was seen"),
    doc("c.flag", "c.flag=red", "The card's colored flag: none, red, orange, green, blue, pink, turquoise or purple"),
    doc("c.custom_data", "c.custom_data.key=1", "A value in the card's custom data"),
    doc("c.rated", "c.rated[>=today-7d]=1", "A rating the card got in a review, from 1 (again) to 4 (easy), in reviews at the time in brackets if there are any"),
    doc("c.postponed", "c.postponed[today]", "Whether the card's due date was moved later without a review, at the time in brackets if there is one"),
    doc("c.reviewed", "c.reviewed>=today-7d", "When the card was last reviewed"),
    doc("c.reps", "c.reps>=10", "How many times the card was reviewed"),
    doc("c.lapses", "c.lapses>=3", "How many times the card was forgotten after it had been learned"),
    doc("c.leech", "c.leech", "Whether the card lapsed at least `lapses_threshold` times, as for leeches"),
    doc("c.interval", "c.interval>=30", "Days from the card's last review to when it is due"),
    doc("c.retrievability", "c.retrievability<0.8", "How likely you are to recall the card now, or at a time in brackets as in `c.retrievability[2027-05-01]`, from 0 to 1, as its scheduler predicts"),
    doc("c.count", "c.count>=2", "How many cards the note has"),
    doc("c.cloze", "c.cloze~Paris", "The text of the card's cloze"),
    doc("goal", "goal=\"may-exam/prob 1\"", "A card of the goal of the settings with this name, or of one of its parts, written after a `/`"),
    doc("sort_by_asc", "sort_by_asc=c.due", "Sorts by a field, smallest first"),
    doc("sort_by_desc", "sort_by_desc=created_at", "Sorts by a field, largest first"),
    doc("limit", "limit=10", "Returns at most this many results"),
];

/// The fields whose names are close to `name`, best first, for a "did you mean" hint. A field
/// matches if it is a few edits away, if it starts with `name`, or either of those once its `c.` is
/// left off, so `due` suggests `c.due`.
fn similar_fields(name: &str) -> Vec<&'static str> {
    let name = name.to_lowercase();
    let max_distance = (name.chars().count() / 3).max(1);
    let mut matches = FIELDS
        .iter()
        .filter_map(|field| {
            let short = field.name.strip_prefix("c.").unwrap_or(field.name);
            let distance = edit_distance(&name, field.name).min(edit_distance(&name, short));
            let is_prefix = name.chars().count() >= 3
                && (field.name.starts_with(&name) || short.starts_with(&name));
            (distance <= max_distance || is_prefix).then_some((distance, field.name))
        })
        .collect::<Vec<_>>();
    matches.sort_by_key(|(distance, _)| *distance);
    matches.into_iter().map(|(_, name)| name).collect()
}

/// `names` as a list for a sentence, like `` `a`, `b` or `c` ``.
fn or_list(names: &[&str]) -> String {
    let quoted = names
        .iter()
        .map(|name| format!("`{name}`"))
        .collect::<Vec<_>>();
    match quoted.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// The Levenshtein distance between `a` and `b`, in characters.
fn edit_distance(a: &str, b: &str) -> usize {
    let b = b.chars().collect::<Vec<_>>();
    let mut previous = (0..=b.len()).collect::<Vec<_>>();
    for (i, a_char) in a.chars().enumerate() {
        let mut current = vec![i + 1];
        for (j, b_char) in b.iter().enumerate() {
            let substitution = previous[j] + usize::from(a_char != *b_char);
            current.push(substitution.min(previous[j + 1] + 1).min(current[j] + 1));
        }
        previous = current;
    }
    previous[b.len()]
}

/// The SQLite JSON path, like `$.x.y[1]` or `$."a's key"`, of the path written after
/// `custom_data`, like `.x.y[1]` or `["a's key"]`. SQLite only has `.key` and `[n]` steps, so that
/// is all a path can have.
fn json_path(written: &str) -> Result<String, Error> {
    fn push_key(path: &mut String, key: &str) -> Result<(), Error> {
        if key.is_empty() {
            return Err(miette!(
                "A key is missing. Write `.key`, `[0]` or `[\"a key\"]`"
            ));
        }
        if key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            path.push('.');
            path.push_str(key);
        } else if key.contains('"') {
            return Err(miette!("The key `{key}` can't contain `\"`"));
        } else {
            let _ = write!(path, ".\"{key}\"");
        }
        Ok(())
    }
    let mut path = String::from("$");
    let mut rest = written;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('.') {
            let end = after.find(['.', '[']).unwrap_or(after.len());
            push_key(&mut path, &after[..end])?;
            rest = &after[end..];
        } else if let Some(after) = rest.strip_prefix('[') {
            let mut chars = after.char_indices();
            let (key, after_key) = match chars.next() {
                // A quoted key, like `["a's key"]`
                Some((_, open)) if is_quote(open) => {
                    let mut key = String::new();
                    let mut end = None;
                    while let Some((i, c)) = chars.next() {
                        match c {
                            '\\' => key.extend(chars.next().map(|(_, c)| c)),
                            c if c == '"' || (open != '"' && is_quote(c)) => {
                                end = Some(i + c.len_utf8());
                                break;
                            }
                            c => key.push(c),
                        }
                    }
                    let end = end.ok_or_else(|| miette!("A quoted key is never closed"))?;
                    push_key(&mut path, &key)?;
                    (key, &after[end..])
                }
                // An array index, like `[1]`
                _ => {
                    let end = after.find(']').unwrap_or(after.len());
                    let index = &after[..end];
                    if index.is_empty() || !index.chars().all(|c| c.is_ascii_digit()) {
                        return Err(miette!(
                            "`[{index}]` is not an array index. Write a number, like `[0]`, or a key in quotes, like `[\"a key\"]`"
                        ));
                    }
                    let _ = write!(path, "[{index}]");
                    (index.to_string(), &after[end..])
                }
            };
            rest = after_key
                .strip_prefix(']')
                .ok_or_else(|| miette!("Missing `]` after `[{key}`"))?;
        } else {
            return Err(miette!(
                "Unexpected `{rest}`. Write `.key`, `[0]` or `[\"a key\"]`"
            ));
        }
    }
    Ok(path)
}

#[derive(Debug, Clone, PartialEq)]
enum FieldType {
    Integer,
    Float,
    String,
    DateTime,
    Json,
    Boolean,
    Regex,
}

impl FieldType {
    /// How to write a value of the type, for errors.
    fn how_to_write(&self) -> &'static str {
        match self {
            FieldType::Integer => "Write a whole number, like `3`",
            FieldType::Float => "Write a number, like `0.9` or `3`",
            FieldType::String => "Write a word, or text in quotes",
            FieldType::DateTime => "Write a date, like `2026-10-17`, `today+1d` or `now-12h`",
            FieldType::Json => "Write a number, text, `true` or `false`",
            FieldType::Boolean => "Write `true` or `false`",
            FieldType::Regex => "Write a regex, like `re:\"^a\"`",
        }
    }

    /// The kind of value the type holds, for errors, like `a number`.
    fn describe(&self) -> &'static str {
        match self {
            FieldType::Integer => "a whole number",
            FieldType::Float => "a number",
            FieldType::String => "text",
            FieldType::DateTime => "a date",
            FieldType::Json => "JSON",
            FieldType::Boolean => "`true` or `false`",
            FieldType::Regex => "a regex",
        }
    }
}

fn unknown_field_error(f: &str) -> Error {
    let similar = similar_fields(f);
    let all = FIELDS.iter().map(|field| field.name).collect::<Vec<_>>();
    if similar.is_empty() {
        miette!(
            help = format!("The fields are {}", all.join(", ")),
            "Unknown field `{f}`",
        )
    } else {
        miette!(
            help = "`spares note search --fields` lists the fields",
            "Unknown field `{f}`: did you mean {}?",
            or_list(&similar),
        )
    }
}

impl Field {
    fn from_str(value_str: &str) -> Result<Field, Error> {
        if value_str.is_empty() {
            return Ok(Self::default());
        }
        let normalized_value_str = if value_str.starts_with("card.") {
            value_str.replacen("card.", "c.", 1)
        } else {
            value_str.to_string()
        };
        // Ratings in reviews at a time, like `c.rated[>=today-7d]`, and postponements, like
        // `c.postponed[today]`.
        if let Some(range) = normalized_value_str
            .strip_prefix("c.rated[")
            .and_then(|rest| rest.strip_suffix(']'))
        {
            return Ok(Field::Card(CardField::Rated(Some(range.to_string()))));
        }
        if let Some(time) = normalized_value_str
            .strip_prefix("c.retrievability[")
            .and_then(|rest| rest.strip_suffix(']'))
        {
            return Ok(Field::Card(CardField::Retrievability(Some(
                time.to_string(),
            ))));
        }
        if let Some(range) = normalized_value_str
            .strip_prefix("c.postponed[")
            .and_then(|rest| rest.strip_suffix(']'))
        {
            return Ok(Field::Card(CardField::Postponed(Some(range.to_string()))));
        }
        // A path into custom data, like `custom_data.x.y[1]`.
        for (prefix, is_card) in [("custom_data", false), ("c.custom_data", true)] {
            if let Some(path) = normalized_value_str.strip_prefix(prefix)
                && (path.starts_with('.') || path.starts_with('['))
            {
                let path = json_path(path)
                    .map_err(|e| e.wrap_err(format!("in the path of `{value_str}`")))?;
                return Ok(if is_card {
                    Field::Card(CardField::CustomData(path))
                } else {
                    Field::Note(NoteField::CustomData(path))
                });
            }
        }
        match normalized_value_str.as_str() {
            "id" => Ok(Field::Note(NoteField::Id)),
            "data" => Ok(Field::Note(NoteField::Data)),
            "created_at" => Ok(Field::Note(NoteField::CreatedAt)),
            "updated_at" => Ok(Field::Note(NoteField::UpdatedAt)),
            "parser_name" => Ok(Field::Note(NoteField::ParserName)),
            "tag" => Ok(Field::Note(NoteField::Tag)),
            "keyword" => Ok(Field::Note(NoteField::Keyword)),
            "custom_data" => Ok(Field::Note(NoteField::CustomData("$".to_string()))),
            "linked_to_note" => Ok(Field::Note(NoteField::LinkedToNote)),
            "linked_to_keyword" => Ok(Field::Note(NoteField::LinkedToKeyword)),
            "linked_from_note" => Ok(Field::Note(NoteField::LinkedFromNote)),
            "link_relation" => Ok(Field::Note(NoteField::LinkRelation)),
            "prerequisite_of" => Ok(Field::Note(NoteField::PrerequisiteOf)),
            "dependent_of" => Ok(Field::Note(NoteField::DependentOf)),
            "position" => Ok(Field::Note(NoteField::Position)),
            "in_link_cycle" => Ok(Field::Note(NoteField::InLinkCycle)),
            "c.id" => Ok(Field::Card(CardField::Id)),
            "c.created_at" => Ok(Field::Card(CardField::CreatedAt)),
            "c.updated_at" => Ok(Field::Card(CardField::UpdatedAt)),
            "c.due" => Ok(Field::Card(CardField::Due)),
            "c.stability" => Ok(Field::Card(CardField::Stability)),
            "c.difficulty" => Ok(Field::Card(CardField::Difficulty)),
            "c.desired_retention" => Ok(Field::Card(CardField::DesiredRetention)),
            // "c.special_state" => Ok(Field::Card(CardField::SpecialState)),
            "c.suspended" => Ok(Field::Card(CardField::Suspended)),
            "c.user_buried" => Ok(Field::Card(CardField::UserBuried)),
            "c.scheduler_buried" => Ok(Field::Card(CardField::SchedulerBuried)),
            "c.waiting_on_links" => Ok(Field::Card(CardField::WaitingOnLinks)),
            "c.state" => Ok(Field::Card(CardField::State)),
            "c.flag" => Ok(Field::Card(CardField::Flag)),
            "c.custom_data" => Ok(Field::Card(CardField::CustomData("$".to_string()))),
            "c.rated" => Ok(Field::Card(CardField::Rated(None))),
            "c.postponed" => Ok(Field::Card(CardField::Postponed(None))),
            "c.reviewed" => Ok(Field::Card(CardField::Reviewed)),
            "c.reps" => Ok(Field::Card(CardField::Reps)),
            "c.lapses" => Ok(Field::Card(CardField::Lapses)),
            "c.leech" => Ok(Field::Card(CardField::Leech)),
            "c.interval" => Ok(Field::Card(CardField::Interval)),
            "c.retrievability" => Ok(Field::Card(CardField::Retrievability(None))),
            "c.count" => Ok(Field::Card(CardField::Count)),
            "c.cloze" => Ok(Field::Card(CardField::Cloze)),
            "goal" => Ok(Field::Card(CardField::Goal)),
            "sort_by_asc" => Ok(Field::SortAsc(String::new())),
            "sort_by_desc" => Ok(Field::SortDesc(String::new())),
            "limit" => Ok(Field::Limit),
            f => Err(unknown_field_error(f)),
        }
    }

    #[expect(clippy::too_many_lines)]
    fn to_sql_str(&self, value_str: &str, context: &EvaluationContext) -> Result<String, Error> {
        let with_op = move |field_name: &str| format!("{} {}", field_name, value_str);
        // Never NULL, so negating it matches the cards that have no value, like new cards.
        let never_null = move |expr: &str| format!("COALESCE({expr} {value_str}, 0)");
        // `IS` is never NULL, unlike `=`, so `-c.suspended` matches the cards with no special state.
        let special_state = |state: crate::model::SpecialState| {
            let not = if value_str.contains("false") {
                " NOT"
            } else {
                ""
            };
            format!("c.special_state IS{not} {}", state as u8)
        };
        Ok(match self {
            Field::Note(note_field) => match note_field {
                NoteField::Id => with_op("n.id"),
                NoteField::Data => with_op("n.data"),
                NoteField::CreatedAt => with_op("n.created_at"),
                NoteField::UpdatedAt => with_op("n.updated_at"),
                NoteField::ParserName => with_op("p.name"),
                // The note's tags, or the card's. On note searches, check card tags via a
                // correlated subquery over `card c2` so `-tag=x` is the exact complement of
                // `tag=x` even for multi-card notes.
                NoteField::Tag => match context.output_type {
                    EvaluatorReturnItemType::Notes | EvaluatorReturnItemType::NoteIds => format!(
                        "(EXISTS (SELECT 1 FROM note_tag nt JOIN tag t ON nt.tag_id = t.id WHERE nt.note_id = n.id AND {value_str}) OR EXISTS (SELECT 1 FROM card c2 JOIN card_tag ct ON ct.card_id = c2.id JOIN tag t ON ct.tag_id = t.id WHERE c2.note_id = n.id AND {value_str}))"
                    ),
                    EvaluatorReturnItemType::Cards | EvaluatorReturnItemType::CardIds => format!(
                        "(EXISTS (SELECT 1 FROM note_tag nt JOIN tag t ON nt.tag_id = t.id WHERE nt.note_id = n.id AND {value_str}) OR EXISTS (SELECT 1 FROM card_tag ct JOIN tag t ON ct.tag_id = t.id WHERE ct.card_id = c.id AND {value_str}))"
                    ),
                },
                NoteField::Keyword => {
                    format!(
                        "EXISTS (SELECT 1 FROM note_keyword nk WHERE nk.note_id = n.id AND nk.keyword {})",
                        value_str
                    )
                }
                // Never NULL, so `-custom_data.x=1` matches notes without `x`.
                NoteField::CustomData(json_path) => {
                    format!(
                        "COALESCE(json_extract(n.custom_data, {}) {}, 0)",
                        sql_string(json_path),
                        value_str
                    )
                }
                NoteField::LinkedToNote => {
                    format!(
                        "EXISTS (SELECT 1 FROM note_link nl WHERE nl.parent_note_id = n.id AND nl.linked_note_id {})",
                        value_str
                    )
                }
                NoteField::LinkedToKeyword => {
                    format!(
                        "EXISTS (SELECT 1 FROM note_link nl WHERE nl.parent_note_id = n.id AND nl.searched_keyword {})",
                        value_str
                    )
                }
                NoteField::LinkedFromNote => {
                    format!(
                        "EXISTS (SELECT 1 FROM note_link nl WHERE nl.linked_note_id = n.id AND nl.parent_note_id {})",
                        value_str
                    )
                }
                NoteField::LinkRelation => link_relation_sql(value_str),
                NoteField::PrerequisiteOf | NoteField::DependentOf => {
                    link_walk_from_sql(self, value_str)
                }
                NoteField::Position => with_op(&position_sql("n")),
                NoteField::InLinkCycle => {
                    let wanted = u8::from(!value_str.contains("false"));
                    format!("{} = {wanted}", in_link_cycle_sql("n"))
                }
            },
            Field::Card(card_field) => match card_field {
                CardField::Id => with_op("c.id"),
                CardField::CreatedAt => with_op("c.created_at"),
                CardField::UpdatedAt => with_op("c.updated_at"),
                CardField::Due => with_op("c.due"),
                CardField::Stability => with_op("c.stability"),
                CardField::Difficulty => with_op("c.difficulty"),
                CardField::DesiredRetention => with_op("c.desired_retention"),
                // CardField::SpecialState => "c.special_state".to_string(),
                CardField::Suspended => special_state(crate::model::SpecialState::Suspended),
                CardField::UserBuried => special_state(crate::model::SpecialState::UserBuried),
                CardField::SchedulerBuried => {
                    special_state(crate::model::SpecialState::SchedulerBuried)
                }
                CardField::WaitingOnLinks => {
                    unreachable!("needs the config, see `evaluate_comparison`")
                }
                CardField::Leech => unreachable!("needs the config, see `leech_sql`"),
                CardField::Goal => unreachable!("needs the config, see `goal_condition`"),
                CardField::State => with_op("c.state"),
                CardField::Flag => with_op("c.flag"),
                CardField::CustomData(json_path) => {
                    format!(
                        "COALESCE(json_extract(c.custom_data, {}) {}, 0)",
                        sql_string(json_path),
                        value_str
                    )
                }
                CardField::Rated(range) => rated_sql(Some(value_str), range.as_deref(), context)?,
                CardField::Postponed(range) => {
                    postponed_sql(!value_str.contains("false"), range.as_deref(), context)?
                }
                CardField::Reviewed => never_null(&last_rated_sql()),
                CardField::Reps => with_op(&reps_sql()),
                CardField::Lapses => with_op(&lapses_sql()),
                CardField::Interval => never_null(&interval_sql()),
                // `value_str` is the whole comparison, see `retrievability_sql`.
                CardField::Retrievability(_) => format!("COALESCE({value_str}, 0)"),
                CardField::ReviewedAt => with_op("rl.reviewed_at"),
                CardField::Count => {
                    with_op("(SELECT COUNT(*) FROM card c2 WHERE c2.note_id = n.id)")
                }
                CardField::Cloze => {
                    // Cannot be evaluated in SQL — matched in memory after SQL fetch.
                    // Return a tautology so other SQL conditions still apply.
                    "1".to_string()
                }
            },
            Field::SortAsc(_) | Field::SortDesc(_) | Field::Limit => String::new(),
        })
    }

    /// The kind of value the field holds, as listed by `spares note search --fields`.
    fn kind_name(&self) -> &'static str {
        match self {
            Field::Note(
                NoteField::Id
                | NoteField::LinkedToNote
                | NoteField::LinkedFromNote
                | NoteField::PrerequisiteOf
                | NoteField::DependentOf,
            ) => "note id",
            Field::Card(CardField::State) => "card state",
            Field::Card(CardField::Flag) => "card flag",
            Field::SortAsc(_) | Field::SortDesc(_) => "field",
            _ => match self.get_field_type() {
                FieldType::Integer => "whole number",
                FieldType::Float => "number",
                FieldType::String => "text",
                FieldType::DateTime => "date",
                FieldType::Json => "JSON",
                FieldType::Boolean => "true or false",
                FieldType::Regex => "regex",
            },
        }
    }

    fn get_field_type(&self) -> FieldType {
        match self {
            Field::Note(note_field) => match note_field {
                NoteField::Id
                | NoteField::LinkedToNote
                | NoteField::LinkedFromNote
                | NoteField::PrerequisiteOf
                | NoteField::DependentOf
                | NoteField::Position => FieldType::Integer,
                NoteField::InLinkCycle => FieldType::Boolean,
                NoteField::Data
                | NoteField::Keyword
                | NoteField::ParserName
                | NoteField::Tag
                | NoteField::LinkedToKeyword
                | NoteField::LinkRelation => FieldType::String,
                NoteField::CreatedAt | NoteField::UpdatedAt => FieldType::DateTime,
                NoteField::CustomData(_) => FieldType::Json,
            },
            Field::Card(card_field) => match card_field {
                CardField::Id
                | CardField::Rated(_)
                | CardField::State
                | CardField::Flag
                | CardField::Count
                | CardField::Reps
                | CardField::Lapses => FieldType::Integer,
                CardField::CreatedAt
                | CardField::UpdatedAt
                | CardField::Due
                | CardField::Reviewed
                | CardField::ReviewedAt => FieldType::DateTime,
                CardField::Stability
                | CardField::Difficulty
                | CardField::DesiredRetention
                | CardField::Interval
                | CardField::Retrievability(_) => FieldType::Float,
                CardField::Suspended
                | CardField::UserBuried
                | CardField::SchedulerBuried
                | CardField::WaitingOnLinks
                | CardField::Leech
                | CardField::Postponed(_) => FieldType::Boolean,
                CardField::CustomData(_) => FieldType::Json,
                CardField::Cloze | CardField::Goal => FieldType::String,
            },
            Field::SortAsc(_) | Field::SortDesc(_) | Field::Limit => FieldType::Integer,
        }
    }

    /// Whether `field` can be passed to `sort_by_asc` / `sort_by_desc` (without reading config).
    fn is_sortable(field: &Field) -> bool {
        matches!(
            field,
            Field::Note(
                NoteField::Id
                    | NoteField::CreatedAt
                    | NoteField::UpdatedAt
                    | NoteField::Position
                    | NoteField::ParserName
                    | NoteField::Data
                    | NoteField::Keyword
                    | NoteField::Tag
                    | NoteField::LinkedToKeyword
                    | NoteField::LinkRelation
            ) | Field::Card(
                CardField::Id
                    | CardField::CreatedAt
                    | CardField::UpdatedAt
                    | CardField::Due
                    | CardField::Stability
                    | CardField::Difficulty
                    | CardField::DesiredRetention
                    | CardField::State
                    | CardField::Flag
                    | CardField::Count
                    | CardField::Reviewed
                    | CardField::Reps
                    | CardField::Lapses
                    | CardField::Interval
                    | CardField::Retrievability(None)
            )
        )
    }

    fn to_order_by_expr(field: &Field, context: &EvaluationContext) -> Result<String, Error> {
        let field_type = field.get_field_type();
        match field_type {
            FieldType::Integer | FieldType::Float | FieldType::DateTime | FieldType::String => {}
            _ => {
                return Err(miette!("it holds {}", field_type.describe()));
            }
        }
        let is_notes = matches!(
            context.output_type,
            EvaluatorReturnItemType::Notes | EvaluatorReturnItemType::NoteIds
        );
        match field {
            Field::Note(note_field) => match note_field {
                NoteField::Id => Ok("n.id".to_string()),
                NoteField::LinkedToNote
                | NoteField::LinkedFromNote
                | NoteField::PrerequisiteOf
                | NoteField::DependentOf => Err(miette!("a note can have many links")),
                NoteField::CreatedAt => Ok("n.created_at".to_string()),
                NoteField::UpdatedAt => Ok("n.updated_at".to_string()),
                NoteField::Position => Ok(position_sql("n")),
                NoteField::ParserName => Ok("p.name".to_string()),
                NoteField::Data => Ok("n.data".to_string()),
                NoteField::Keyword => Ok(
                    "(SELECT min(nk.keyword) FROM note_keyword nk WHERE nk.note_id = n.id)"
                        .to_string(),
                ),
                NoteField::Tag => Ok(if is_notes {
                    "(SELECT min(name) FROM (SELECT t.name FROM note_tag nt JOIN tag t ON nt.tag_id = t.id WHERE nt.note_id = n.id UNION ALL SELECT t.name FROM card c2 JOIN card_tag ct ON ct.card_id = c2.id JOIN tag t ON ct.tag_id = t.id WHERE c2.note_id = n.id))"
                        .to_string()
                } else {
                    "(SELECT min(name) FROM (SELECT t.name FROM note_tag nt JOIN tag t ON nt.tag_id = t.id WHERE nt.note_id = n.id UNION ALL SELECT t.name FROM card_tag ct JOIN tag t ON ct.tag_id = t.id WHERE ct.card_id = c.id))"
                        .to_string()
                }),
                NoteField::LinkedToKeyword => Ok(
                    "(SELECT min(nl.searched_keyword) FROM note_link nl WHERE nl.parent_note_id = n.id)"
                        .to_string(),
                ),
                NoteField::LinkRelation => Ok(format!(
                    "(SELECT min({LINK_RELATION_NAME_SQL}) FROM note_link nl WHERE nl.parent_note_id = n.id)"
                )),
                // Unsupported types
                NoteField::CustomData(_) => Err(miette!("it holds JSON")),
                NoteField::InLinkCycle => Err(miette!("it can't be sorted")),
            },
            Field::Card(card_field) => match card_field {
                CardField::Id => Ok("c.id".to_string()),
                CardField::CreatedAt => Ok("c.created_at".to_string()),
                CardField::UpdatedAt => Ok("c.updated_at".to_string()),
                CardField::Due => Ok("c.due".to_string()),
                // New cards have no meaningful stability or difficulty (the UI displays `—`), so
                // treat them as NULL and put them last in either sort direction.
                CardField::Stability => {
                    Ok(format!("(CASE WHEN c.state != {NEW_CARD_STATE} THEN c.stability END)"))
                }
                CardField::Difficulty => {
                    Ok(format!("(CASE WHEN c.state != {NEW_CARD_STATE} THEN c.difficulty END)"))
                }
                CardField::DesiredRetention => Ok("c.desired_retention".to_string()),
                CardField::State => Ok("c.state".to_string()),
                CardField::Flag => Ok("c.flag".to_string()),
                CardField::Count => {
                    Ok("(SELECT COUNT(*) FROM card c2 WHERE c2.note_id = n.id)".to_string())
                }
                CardField::Reviewed => Ok(if is_notes {
                    // On note searches, sort by the note's latest review across all of its cards,
                    // matching `NotesPage`'s "Last reviewed" column.
                    format!(
                        "(SELECT MAX(rl.reviewed_at) FROM review_log rl JOIN card c2 ON c2.id = rl.card_id WHERE c2.note_id = n.id AND rl.kind = {})",
                        ReviewLogKind::Review as u8
                    )
                } else {
                    last_rated_sql()
                }),
                CardField::Reps => Ok(reps_sql()),
                CardField::Lapses => Ok(lapses_sql()),
                CardField::Interval => Ok(interval_sql()),
                CardField::Retrievability(None) => Ok(retrievability_sql(context.config()?)),
                CardField::Retrievability(Some(_)) => Err(miette!(
                    "only `c.retrievability` now can be sorted by, not at a time"
                )),
                // Unsupported types
                // A card can have many ratings, so there is none to sort by.
                CardField::Rated(_) => Err(miette!("a card can have many ratings")),
                CardField::ReviewedAt => Err(miette!("it isn't a field of cards")),
                CardField::Suspended
                | CardField::UserBuried
                | CardField::SchedulerBuried
                | CardField::WaitingOnLinks
                | CardField::Leech
                | CardField::Postponed(_)
                | CardField::CustomData(_)
                | CardField::Cloze
                | CardField::Goal => Err(miette!("it can't be sorted")),
            },
            Field::SortAsc(_) | Field::SortDesc(_) | Field::Limit => {
                Err(miette!("it isn't a field of notes or cards"))
            }
        }
    }
}

#[derive(Default)]
#[allow(clippy::struct_excessive_bools)]
struct TableRequirements {
    needs_parser: bool,
    needs_card: bool,
    needs_review_log: bool,
    /// Set when a `c.cloze` condition is present; causes `build_query` to include
    /// `n.data AS note_data` in the `Cards` SELECT for in-memory cloze filtering.
    needs_note_data: bool,
}

impl TableRequirements {
    fn analyze_field(field: Field) -> TableRequirements {
        let mut req = TableRequirements::default();
        match field {
            Field::Note(NoteField::ParserName) => req.needs_parser = true,
            Field::Card(card_field) => match card_field {
                // `c.count` only queries `n.id` in a correlated subquery.
                CardField::Count => {}
                CardField::Cloze => {
                    req.needs_card = true;
                    req.needs_note_data = true;
                }
                _ => req.needs_card = true,
            },
            // Sort fields don't have requirements until we know the target field name,
            // which is determined during evaluation, not parsing
            Field::Note(_) | Field::SortAsc(_) | Field::SortDesc(_) | Field::Limit => {}
        }
        req
    }

    fn merge(&mut self, other: &TableRequirements) {
        self.needs_parser |= other.needs_parser;
        self.needs_card |= other.needs_card;
        self.needs_review_log |= other.needs_review_log;
        self.needs_note_data |= other.needs_note_data;
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum EvaluatorReturnItemType {
    Notes,
    NoteIds,
    Cards,
    CardIds,
}

struct EvaluationContext {
    query_builder: QueryBuilder<Sqlite>,
    params: Vec<String>,
    field: Option<Field>,
    value_type: Option<FieldType>,
    table_requirements: TableRequirements,
    where_clauses: Vec<String>,
    root_context: bool,
    order_by: Vec<String>,
    limit: Option<u64>,
    /// The item type of the outermost query. Limited `or` branches select this item type's ids.
    output_type: EvaluatorReturnItemType,
    /// See [`Evaluator::scope`].
    scope_clause: Option<String>,
    /// The words results are ranked by, for [`relevance_cte`].
    relevance_match: Option<String>,
    /// the settings, read the first time a comparison needs it and shared with the children, so
    /// that a query comparing several such fields reads it once
    config: Arc<OnceLock<Result<SparesExternalConfig, String>>>,
}

impl EvaluationContext {
    fn new(output_type: EvaluatorReturnItemType, scope_clause: Option<String>) -> Self {
        Self {
            query_builder: QueryBuilder::new(""),
            params: Vec::new(),
            field: None,
            value_type: None,
            table_requirements: TableRequirements::default(),
            where_clauses: Vec::new(),
            root_context: false,
            order_by: Vec::new(),
            limit: None,
            output_type,
            scope_clause,
            relevance_match: None,
            config: Arc::default(),
        }
    }

    /// The zone days are told apart in. See [`Zone::from_config`].
    fn zone(&self) -> Result<Zone, Error> {
        Ok(Zone::from_config(self.config()?))
    }

    fn config(&self) -> Result<&SparesExternalConfig, Error> {
        self.config
            .get_or_init(|| read_external_config().map_err(|e| e.to_string()))
            .as_ref()
            .map_err(|e| miette!("{e}"))
    }

    /// A fresh context for evaluating a subtree of this one's expression.
    fn child(&self) -> Self {
        Self {
            config: Arc::clone(&self.config),
            ..Self::new(self.output_type, self.scope_clause.clone())
        }
    }

    /// Compiles this context, which holds an `or` branch that set its own `limit`, into an
    /// `id IN (subquery)` clause, so the limit applies to that branch alone.
    fn into_limited_branch_clause(mut self) -> Result<String, Error> {
        if self.table_requirements.needs_note_data {
            return Err(miette!(
                "c.cloze cannot be used inside a limited group. Cloze matching happens after the database query, so it can't be limited per group."
            ));
        }
        if let Some(scope) = self.scope_clause.clone() {
            self.table_requirements.needs_card = true;
            self.add_where_clause(format!("({scope})"));
        }
        self.complete_order_by(self.output_type);
        let (id_column, subquery_type) = match self.output_type {
            EvaluatorReturnItemType::Notes | EvaluatorReturnItemType::NoteIds => {
                ("n.id", EvaluatorReturnItemType::NoteIds)
            }
            EvaluatorReturnItemType::Cards | EvaluatorReturnItemType::CardIds => {
                ("c.id", EvaluatorReturnItemType::CardIds)
            }
        };
        Ok(format!(
            "{id_column} IN ({})",
            self.build_query(subquery_type)
        ))
    }

    /// Makes the order of `output_type` results deterministic, so that a limit keeps the same
    /// items each time. The query's sort is followed by the id, and without a sort, cards come in
    /// the order review shows them by default (the cards due the longest first) and notes by id.
    fn complete_order_by(&mut self, output_type: EvaluatorReturnItemType) {
        let default = default_order(output_type);
        let id = match output_type {
            EvaluatorReturnItemType::Notes | EvaluatorReturnItemType::NoteIds => "n.id",
            EvaluatorReturnItemType::Cards | EvaluatorReturnItemType::CardIds => "c.id",
        };
        if self.order_by.is_empty() {
            self.order_by
                .extend(default.iter().map(ToString::to_string));
        } else if !self
            .order_by
            .iter()
            .any(|term| term.strip_suffix(" ASC").or(term.strip_suffix(" DESC")) == Some(id))
        {
            self.order_by.push(format!("{id} ASC"));
        }
    }

    fn build_query(&mut self, output_type: EvaluatorReturnItemType) -> String {
        if let Some(words) = &self.relevance_match {
            self.query_builder.push(relevance_cte(words));
        }
        // Start with base table
        match output_type {
            EvaluatorReturnItemType::Notes => {
                self.query_builder
                    .push("SELECT DISTINCT n.*, p.name FROM note n");
            }
            EvaluatorReturnItemType::NoteIds => {
                self.query_builder.push("SELECT DISTINCT n.id FROM note n");
            }
            EvaluatorReturnItemType::Cards => {
                if self.table_requirements.needs_note_data {
                    self.query_builder
                        .push("SELECT DISTINCT c.*, p.name, n.data AS note_data FROM card c");
                } else {
                    self.query_builder
                        .push("SELECT DISTINCT c.*, p.name FROM card c");
                }
                self.query_builder
                    .push(" LEFT JOIN note n ON n.id = c.note_id");
            }
            EvaluatorReturnItemType::CardIds => {
                self.query_builder.push("SELECT DISTINCT c.id FROM card c");
                self.query_builder
                    .push(" LEFT JOIN note n ON n.id = c.note_id");
            }
        }

        // Add necessary JOINs based on requirements
        if self.table_requirements.needs_card
            && !matches!(
                output_type,
                EvaluatorReturnItemType::Cards | EvaluatorReturnItemType::CardIds
            )
        {
            self.query_builder
                .push(" LEFT JOIN card c ON n.id = c.note_id");
        }
        if self.table_requirements.needs_parser {
            self.query_builder
                .push(" LEFT JOIN parser p ON n.parser_id = p.id");
        }

        // Add WHERE clause if we have conditions
        if !self.where_clauses.is_empty() {
            self.query_builder.push(" WHERE ");
            for (i, clause) in self.where_clauses.iter().enumerate() {
                if i > 0 {
                    self.query_builder.push(" AND ");
                }
                self.query_builder.push(clause);
            }
        }

        if !self.order_by.is_empty() {
            self.query_builder.push(" ORDER BY ");
            for (i, ob) in self.order_by.iter().enumerate() {
                if i > 0 {
                    self.query_builder.push(", ");
                }
                self.query_builder.push(ob);
            }
        }

        if let Some(limit) = self.limit {
            self.query_builder.push(format!(" LIMIT {}", limit));
        }

        self.query_builder.sql().as_str().to_owned()
    }

    fn add_where_clause(&mut self, clause: String) {
        self.where_clauses.push(clause);
    }
}

/// The order of results when the query has no sort: notes by id, and cards in review order.
fn default_order(output_type: EvaluatorReturnItemType) -> &'static [&'static str] {
    match output_type {
        EvaluatorReturnItemType::Notes | EvaluatorReturnItemType::NoteIds => &["n.id ASC"],
        EvaluatorReturnItemType::Cards | EvaluatorReturnItemType::CardIds => {
            &["c.due ASC", "n.created_at ASC", "c.id ASC"]
        }
    }
}

trait Evaluate {
    fn evaluate(&self, context: &mut EvaluationContext) -> Result<(), Error>;
}

impl Evaluate for TokenTree<'_> {
    fn evaluate(&self, context: &mut EvaluationContext) -> Result<(), Error> {
        match self {
            TokenTree::Atom(Atom::Field(name), span) => {
                let req = self.analyze_requirements()?;
                context.table_requirements.merge(&req);
                evaluate_bare_field(name, context).map_err(|e| label_error(e, *span, "this field"))
            }
            TokenTree::Atom(atom, _) => atom.evaluate(context),
            TokenTree::Cons(op, trees) => match op {
                Op::And | Op::Or | Op::Group => {
                    let mut clauses = Vec::new();
                    if trees
                        .iter()
                        .any(|tree| matches!(tree, TokenTree::Atom(Atom::Nil, _)))
                    {
                        return Err(miette!("Empty parentheses"));
                    }
                    for tree in trees {
                        let mut inner_context = context.child();
                        tree.evaluate(&mut inner_context)?;
                        // A parenthesized group with its own limit, like
                        // `(tag=a limit=5) or (tag=b limit=10)` or `tag=a and (tag=b limit=5)`,
                        // becomes a self-contained subquery so the limit applies to the group
                        // it is written in.
                        if matches!(op, Op::Or) && inner_context.limit.is_some() {
                            if !matches!(tree, TokenTree::Cons(Op::Group, _)) {
                                return Err(label_error(
                                    miette!(
                                        "A limit inside an 'or' must be wrapped in parentheses with the conditions it limits, e.g. `(tag=a limit=5) or (tag=b limit=10)`."
                                    ),
                                    tree.span(),
                                    "this has a limit",
                                ));
                            }
                            clauses.push(inner_context.into_limited_branch_clause()?);
                            continue;
                        }
                        if matches!(op, Op::And)
                            && inner_context.limit.is_some()
                            && matches!(tree, TokenTree::Cons(Op::Group, _))
                        {
                            clauses.push(inner_context.into_limited_branch_clause()?);
                            continue;
                        }
                        // Cannot use sort operations with 'or' operator
                        if matches!(op, Op::Or) && !inner_context.order_by.is_empty() {
                            return Err(label_error(
                                miette!(
                                    "Cannot use sort operations with 'or' operator without a limit. Sort operations cannot be used in alternative conditions unless the alternative is a parenthesized group with its own limit."
                                ),
                                tree.span(),
                                "this has a sort",
                            ));
                        }
                        if let Some(clause) = inner_context.where_clauses.first() {
                            clauses.push(clause.clone());
                        }
                        // Merge order_by clauses
                        // This is necessary to not allow sort by conditions
                        // inside groups "c.stability>=2 or (a sort_by_asc=linked_to_note)"
                        context.order_by.extend(inner_context.order_by);
                        // Merge limit
                        if let Some(inner_limit) = inner_context.limit {
                            if context.limit.is_some() {
                                return Err(label_error(
                                    miette!("limit can only be specified once"),
                                    tree.span(),
                                    "another limit",
                                ));
                            }
                            context.limit = Some(inner_limit);
                        }
                        // Merge table requirements
                        context
                            .table_requirements
                            .merge(&inner_context.table_requirements);
                    }
                    let join_op = match op {
                        Op::And => " AND ",
                        Op::Or => " OR ",
                        Op::Group => " ",
                        _ => unreachable!("by outer match"),
                    };
                    if !clauses.is_empty() {
                        let clause_str = clauses.join(join_op);
                        // Only wrap in parentheses if there are multiple clauses
                        if clauses.len() > 1 {
                            context.add_where_clause(format!("({})", clause_str));
                        } else {
                            context.add_where_clause(clause_str);
                        }
                    }
                    Ok(())
                }
                Op::Minus => evaluate_minus(trees, context)
                    .map_err(|e| label_error(e, self.span(), "this is negated")),
                Op::GreaterThan
                | Op::GreaterThanEqual
                | Op::LessThan
                | Op::LessThanEqual
                | Op::Equal
                | Op::Tilde => {
                    let req = self.analyze_requirements()?;
                    context.table_requirements.merge(&req);
                    evaluate_field_value(trees, context, *op, self.span())
                }
            },
        }
    }
}

impl TokenTree<'_> {
    fn analyze_requirements(&self) -> Result<TableRequirements, Error> {
        match self {
            TokenTree::Atom(Atom::Field(field), span) => Ok(TableRequirements::analyze_field(
                Field::from_str(field).map_err(|e| label_error(e, *span, "this field"))?,
            )),
            // A query in parentheses as a value, as in `linked_to_note=(c.state=new)`, is its own
            // query with its own tables.
            TokenTree::Cons(
                Op::Equal
                | Op::GreaterThan
                | Op::GreaterThanEqual
                | Op::LessThan
                | Op::LessThanEqual
                | Op::Tilde,
                trees,
            ) => trees.first().map_or_else(
                || Ok(TableRequirements::default()),
                Self::analyze_requirements,
            ),
            TokenTree::Cons(_, trees) => {
                let mut requirements = TableRequirements::default();
                for tree in trees {
                    requirements.merge(&tree.analyze_requirements()?);
                }
                Ok(requirements)
            }
            TokenTree::Atom(_, _) => Ok(TableRequirements::default()),
        }
    }
}

fn evaluate_minus(trees: &[TokenTree], context: &mut EvaluationContext) -> Result<(), Error> {
    if trees.len() != 1 {
        return Err(miette!("Minus operation requires exactly one operand"));
    }
    if tree_has_limit(&trees[0]) {
        return Err(miette!(
            "Cannot negate limit. Limit cannot be used with the minus operator."
        ));
    }
    let mut inner_context = context.child();
    if !matches!(
        trees[0],
        TokenTree::Atom(Atom::Field(_), _)
            | TokenTree::Cons(
                Op::GreaterThan
                    | Op::GreaterThanEqual
                    | Op::LessThan
                    | Op::LessThanEqual
                    | Op::Equal
                    | Op::Tilde
                    | Op::Group
                    | Op::And
                    | Op::Or
                    | Op::Minus,
                _
            )
    ) {
        return Err(miette!("Minus operation requires a comparison operand."));
    }
    trees[0].evaluate(&mut inner_context)?;
    // Cannot negate sort operations
    if !inner_context.order_by.is_empty() {
        return Err(miette!(
            "Cannot negate sort operations. Sort operations cannot be used with the minus operator."
        ));
    }
    // Cannot negate limit
    if inner_context.limit.is_some() {
        return Err(miette!(
            "Cannot negate limit. Limit cannot be used with the minus operator."
        ));
    }
    // A negated `c.cloze` comparison (after `push_cloze_negations`) is filtered in Rust, so its
    // SQL candidate over-approximation stays `1` rather than `NOT (1)`.
    if is_cloze_comparison(&trees[0]) {
        context.add_where_clause("1".to_string());
        context
            .table_requirements
            .merge(&inner_context.table_requirements);
        return Ok(());
    }
    if let Some(clause) = inner_context.where_clauses.first() {
        if matches!(
            context.output_type,
            EvaluatorReturnItemType::Notes | EvaluatorReturnItemType::NoteIds
        ) && inner_context.table_requirements.needs_card
        {
            // Negating a predicate that touches card fields on a Note search must match notes for
            // which NO card (and no cardless row) satisfies the inner condition, so `-P` is the
            // exact complement of `P` for both multi-card and cardless notes.
            context.add_where_clause(format!(
                "NOT EXISTS (SELECT 1 FROM (SELECT 1) LEFT JOIN card c ON c.note_id = n.id WHERE {clause})"
            ));
            context.table_requirements.needs_parser |=
                inner_context.table_requirements.needs_parser;
            context.table_requirements.needs_review_log |=
                inner_context.table_requirements.needs_review_log;
            context.table_requirements.needs_note_data |=
                inner_context.table_requirements.needs_note_data;
            return Ok(());
        }
        context.add_where_clause(format!("NOT ({})", clause));
    }
    context
        .table_requirements
        .merge(&inner_context.table_requirements);
    Ok(())
}

/// A field on its own, which is a condition only for a custom data path like `custom_data.flag`,
/// `c.rated` / `c.rated[today]`, or `c.postponed[today]`. A boolean field on its own, like
/// `c.suspended`, was already given `=true` by the lexer.
fn evaluate_bare_field(name: &str, context: &mut EvaluationContext) -> Result<(), Error> {
    let (column, path) = match Field::from_str(name)? {
        Field::Note(NoteField::CustomData(path)) => ("n.custom_data", path),
        Field::Card(CardField::CustomData(path)) => ("c.custom_data", path),
        // Any rating ever (`c.rated`) or at the time (`c.rated[today]`).
        Field::Card(CardField::Rated(range)) => {
            context.add_where_clause(rated_sql(None, range.as_deref(), context)?);
            return Ok(());
        }
        // A postponement at the time, as in `c.postponed[today]`.
        Field::Card(CardField::Postponed(Some(range))) => {
            context.add_where_clause(postponed_sql(true, Some(&range), context)?);
            return Ok(());
        }
        _ => {
            let example = field_example(name).unwrap_or("tag=spanish");
            return Err(miette!(
                "`{name}` needs a comparison and a value, as in `{example}`"
            ));
        }
    };
    // `json_type` is NULL for a missing key, so a missing key doesn't match, and `-custom_data.x`
    // does.
    context.add_where_clause(format!(
        "COALESCE(json_type({column}, {}) NOT IN ('false', 'null'), 0)",
        sql_string(&path)
    ));
    Ok(())
}

fn validate_field_value_types(
    field_name: &str,
    field_type: &FieldType,
    value_type: &FieldType,
    value: &TokenTree,
) -> Result<(), Error> {
    match (field_type, value_type) {
        (FieldType::Integer, FieldType::Integer)
        | (FieldType::Float, FieldType::Float | FieldType::Integer)
        | (
            FieldType::String | FieldType::Json,
            FieldType::String
            | FieldType::Integer
            | FieldType::Float
            | FieldType::Boolean
            | FieldType::Regex,
        )
        | (FieldType::DateTime, FieldType::DateTime)
        | (FieldType::Boolean, FieldType::Boolean) => Ok(()),
        _ => {
            let value = match value {
                TokenTree::Atom(Atom::String(s) | Atom::Word(s) | Atom::DateLiteral(s), _) => {
                    s.to_string()
                }
                value => value.to_string(),
            };
            let example = if matches!(field_type, FieldType::Boolean) {
                Some(format!("{field_name}=false"))
            } else {
                field_example(field_name).map(str::to_string)
            };
            let help = match example {
                Some(example) => format!("{}, as in `{example}`", field_type.how_to_write()),
                None => field_type.how_to_write().to_string(),
            };
            Err(miette!(
                help = help,
                "`{field_name}` holds {}, so it can't be compared with {} `{value}`",
                field_type.describe(),
                value_type.describe(),
            ))
        }
    }
}

/// The names of the fields that `sort_by_asc` and `sort_by_desc` accept.
fn sortable_fields() -> Vec<&'static str> {
    FIELDS
        .iter()
        .map(|doc| doc.name)
        .filter(|name| Field::from_str(name).is_ok_and(|field| Field::is_sortable(&field)))
        .collect()
}

/// The fields that queries can use, with the kind of value each holds, from [`FIELDS`].
pub(crate) fn field_infos() -> Vec<crate::search::FieldInfo> {
    FIELDS
        .iter()
        .map(|doc| {
            let field = Field::from_str(doc.name);
            crate::search::FieldInfo {
                name: doc.name,
                kind: field.as_ref().map_or("", Field::kind_name),
                example: doc.example,
                about: doc.about,
                values: match field {
                    Ok(Field::Card(CardField::State)) => {
                        card_states().into_iter().map(|(name, _)| name).collect()
                    }
                    Ok(Field::Card(CardField::Flag)) => crate::model::CardFlag::ALL
                        .iter()
                        .map(|f| f.as_str().to_string())
                        .collect(),
                    Ok(Field::Note(NoteField::LinkRelation)) => {
                        LINK_RELATIONS.iter().map(|s| (*s).to_string()).collect()
                    }
                    _ => Vec::new(),
                },
                sortable: field.is_ok_and(|field| Field::is_sortable(&field)),
            }
        })
        .collect()
}

/// The example of the field written `field_name` in [`FIELDS`], if it has one.
fn field_example(field_name: &str) -> Option<&'static str> {
    let name = match field_name.strip_prefix("card.") {
        Some(rest) => format!("c.{rest}"),
        None => field_name.to_string(),
    };
    FIELDS
        .iter()
        .find(|field| field.name == name)
        .map(|field| field.example)
}

fn validate_field_operator_types(
    field: &Field,
    field_name: &str,
    field_type: &FieldType,
    op: Op,
) -> Result<(), Error> {
    if matches!(
        field,
        Field::Note(
            NoteField::LinkedToNote
                | NoteField::LinkedFromNote
                | NoteField::PrerequisiteOf
                | NoteField::DependentOf
        )
    ) && !matches!(op, Op::Equal)
    {
        return Err(miette!(
            help = match field_example(field_name) {
                Some(example) => format!("Use `=` or `!=`, as in `{example}`"),
                None => "Use `=` or `!=`".to_string(),
            },
            "`{field_name}` holds a note id, so it can't use `{op}`",
        ));
    }
    // A flag's colors have no order (theirs is Anki's arbitrary one), so flags are only matched.
    if matches!(field, Field::Card(CardField::Flag)) && !matches!(op, Op::Equal) {
        return Err(miette!(
            help = "Use `=` or `!=`, as in `c.flag=red` or `c.flag!=none`",
            "`{field_name}` holds a flag, so it can't use `{op}`",
        ));
    }
    match (field_type, op) {
        (
            FieldType::String | FieldType::Boolean,
            Op::LessThan | Op::LessThanEqual | Op::GreaterThan | Op::GreaterThanEqual,
        )
        | (
            FieldType::Integer | FieldType::Float | FieldType::Boolean | FieldType::DateTime,
            Op::Tilde,
        ) => {
            let holds = if matches!(field, Field::Note(NoteField::Id)) {
                "a note id"
            } else {
                field_type.describe()
            };
            Err(miette!(
                help = match (field_type, field_example(field_name)) {
                    (FieldType::String, _) =>
                        "Use `=` to match it exactly or `~` to search within it".to_string(),
                    (FieldType::Boolean, _) => format!("Use `=`, as in `{field_name}=true`"),
                    (_, Some(example)) => {
                        format!("Use `=`, `<`, `<=`, `>` or `>=`, as in `{example}`")
                    }
                    (_, None) => "Use `=`, `<`, `<=`, `>` or `>=`".to_string(),
                },
                "`{field_name}` holds {holds}, so it can't use `{op}`",
            ))
        }
        _ => Ok(()),
    }
}

/// Adds the condition that `trees`, a field and a value, compare by `op`. `span` is where the
/// comparison is written, for errors.
fn evaluate_field_value(
    trees: &[TokenTree],
    context: &mut EvaluationContext,
    op: Op,
    span: Span,
) -> Result<(), Error> {
    if trees.len() != 2 {
        return Err(miette!(
            "Field-value operation requires exactly two operands"
        ));
    }

    // First tree should be the field
    let mut field_context = context.child();
    let TokenTree::Atom(field_atom @ Atom::Field(_), _) = &trees[0] else {
        return Err(miette!("An operator requires a field to operate on."));
    };
    field_atom
        .evaluate(&mut field_context)
        .map_err(|e| label_error(e, trees[0].span(), "this field"))?;
    let field = field_context
        .field
        .ok_or_else(|| miette!("Missing field"))?;
    // The field as written, for errors.
    let field_name = trees[0].to_string();
    if let TokenTree::Cons(Op::Group, query) = &trees[1] {
        return evaluate_link_query(&field, &field_name, query, context, op)
            .map_err(|e| label_error(e, span, "this comparison"));
    }
    evaluate_comparison(&field, &field_name, &trees[1], context, op, span)
        // Errors in the operator mark the whole comparison, and the rest the value.
        .map_err(|e| label_error(e, trees[1].span(), "this value"))
}

/// Adds the condition that the note links to, or is linked from, a note matching `query`, as in
/// `linked_to_note=(tag=history)`. `query` always searches notes.
fn evaluate_link_query(
    field: &Field,
    field_name: &str,
    query: &[TokenTree],
    context: &mut EvaluationContext,
    op: Op,
) -> Result<(), Error> {
    let (this_note, other_note) = match field {
        Field::Note(NoteField::LinkedToNote) => ("parent_note_id", "linked_note_id"),
        Field::Note(NoteField::LinkedFromNote) => ("linked_note_id", "parent_note_id"),
        Field::Note(NoteField::PrerequisiteOf | NoteField::DependentOf) => {
            return evaluate_link_walk(field, field_name, query, context, op);
        }
        _ => {
            return Err(miette!(
                help = "Only `linked_to_note`, `linked_from_note`, `prerequisite_of` and `dependent_of` take a query, as in `linked_to_note=(tag=history)`",
                "`{field_name}` can't be compared with a query in parentheses",
            ));
        }
    };
    if !matches!(op, Op::Equal) {
        return Err(miette!(
            "A query in parentheses can only follow `=` or `!=`, as in `{field_name}=(tag=history)`"
        ));
    }
    let [query] = query else {
        return Err(miette!("Missing query"));
    };
    if matches!(query, TokenTree::Atom(Atom::Nil, _)) {
        return Err(miette!(
            "The parentheses after `{field_name}=` are empty. Write a query in them, as in `{field_name}=(tag=history)`"
        ));
    }
    if tree_has_modifier(query) {
        return Err(miette!(
            "A sort or limit can't go in `{field_name}=(…)`, since it only says which notes are linked"
        ));
    }
    if has_cloze_field(query) {
        return Err(miette!(
            "`c.cloze` can't go in `{field_name}=(…)`, since it is matched after the database query"
        ));
    }
    let mut query_context = EvaluationContext::new(EvaluatorReturnItemType::NoteIds, None);
    query_context.config = Arc::clone(&context.config);
    query.evaluate(&mut query_context)?;
    let notes = query_context.build_query(EvaluatorReturnItemType::NoteIds);
    context.add_where_clause(format!(
        "EXISTS (SELECT 1 FROM note_link nl WHERE nl.{this_note} = n.id AND nl.{other_note} IN ({notes}))"
    ));
    Ok(())
}

/// Adds the condition that the note is reached from a note matching the query in `query`'s
/// parentheses by following links one or more steps (`prerequisite_of`), or reaches one
/// (`dependent_of`). Two options may go in the parentheses, anded with the query:
///
/// - `depth<=N` (or `depth<N`, or `depth=N`): follow at most `N` steps (`depth=N` matches notes
///   at distance `N`). Without it, links are followed as far as they go, cycles included.
/// - `via=(query)`: only step onto notes matching it, so the walk goes through and ends at such
///   notes. `prerequisite_of=(tag=spdes via=(tag=functional-analysis))` is the
///   functional-analysis notes the SPDE notes build on, through functional analysis alone, not
///   through a measure-theory note on the way.
///
/// The query's own notes match only when a walk comes back to them. Links that matched no note
/// are not followed.
fn evaluate_link_walk(
    field: &Field,
    field_name: &str,
    query: &[TokenTree],
    context: &mut EvaluationContext,
    op: Op,
) -> Result<(), Error> {
    if !matches!(op, Op::Equal) {
        return Err(miette!(
            "A query in parentheses can only follow `=` or `!=`, as in `{field_name}=(tag=history)`"
        ));
    }
    let [query] = query else {
        return Err(miette!("Missing query"));
    };
    if matches!(query, TokenTree::Atom(Atom::Nil, _)) {
        return Err(miette!(
            "The parentheses after `{field_name}=` are empty. Write a query in them, as in `{field_name}=(tag=history)`"
        ));
    }
    let mut terms = Vec::new();
    and_terms(query, &mut terms);
    let mut max_depth: Option<(u32, bool)> = None;
    let mut via = None;
    let mut seed_terms = Vec::new();
    for term in terms {
        if let TokenTree::Cons(Op::Minus, inner) = term
            && let Some(option) = inner.iter().find_map(walk_option_in)
        {
            return Err(label_error(
                miette!("`{option}` cannot be negated"),
                term.span(),
                "this option",
            ));
        }
        let TokenTree::Cons(term_op, children) = term else {
            seed_terms.push(term.clone());
            continue;
        };
        let name = match children.first() {
            Some(TokenTree::Atom(Atom::Field(name), _)) => name.as_ref(),
            _ => "",
        };
        match (name, term_op, children.get(1)) {
            ("depth", Op::Equal | Op::LessThanEqual | Op::LessThan, Some(value)) => {
                if max_depth.is_some() {
                    return Err(label_error(
                        miette!("`depth` can only be specified once"),
                        term.span(),
                        "another depth",
                    ));
                }
                max_depth = Some(parse_walk_depth(*term_op, value)?);
            }
            ("depth", _, _) => {
                return Err(label_error(
                    miette!("`depth` is compared with `<=`, `<` or `=`, as in `depth<=2`"),
                    term.span(),
                    "this option",
                ));
            }
            ("via", Op::Equal, Some(TokenTree::Cons(Op::Group, via_query))) => {
                via = Some(parse_walk_via(
                    via.is_some(),
                    term.span(),
                    via_query,
                    context,
                )?);
            }
            ("via", _, _) => {
                return Err(label_error(
                    miette!(
                        "`via` takes a query in parentheses, as in `via=(tag=functional-analysis)`"
                    ),
                    term.span(),
                    "this option",
                ));
            }
            _ => seed_terms.push(term.clone()),
        }
    }
    if let Some(option) = seed_terms.iter().find_map(walk_option_in) {
        return Err(label_error(
            miette!(
                help = format!(
                    "`and` binds tighter than `or`, so the option only goes with the term next to it. Put the query in its own parentheses: `{field_name}=((a or b) {option}=…)`"
                ),
                "`{option}` must apply to the whole query in `{field_name}=(…)`",
            ),
            query.span(),
            "this query",
        ));
    }
    let seed = match seed_terms.len() {
        0 => {
            return Err(miette!(
                "`{field_name}=(…)` needs a query besides its options, as in `{field_name}=(tag=history depth<=2)`"
            ));
        }
        1 => seed_terms.remove(0),
        _ => TokenTree::Cons(Op::And, seed_terms),
    };
    let seed = link_query_notes(&seed, field_name, context)?;
    context.add_where_clause(link_walk_sql(field, &seed, via.as_deref(), max_depth));
    Ok(())
}

fn parse_walk_via(
    already_set: bool,
    span: Span,
    via_query: &[TokenTree],
    context: &mut EvaluationContext,
) -> Result<String, Error> {
    if already_set {
        return Err(label_error(
            miette!("`via` can only be specified once"),
            span,
            "another via",
        ));
    }
    let [via_query] = via_query else {
        return Err(miette!("Missing query in `via=(…)`"));
    };
    link_query_notes(via_query, "via", context)
}

fn parse_walk_depth(term_op: Op, value: &TokenTree) -> Result<(u32, bool), Error> {
    let TokenTree::Atom(Atom::Integer(n), span) = value else {
        return Err(label_error(
            miette!("`depth` takes a whole number of steps, as in `depth<=2`"),
            value.span(),
            "not a whole number",
        ));
    };
    let exact = matches!(term_op, Op::Equal);
    let n = if matches!(term_op, Op::LessThan) {
        *n - 1
    } else {
        *n
    };
    if n < 1 {
        return Err(label_error(
            miette!("`depth` must allow at least one step"),
            *span,
            "this depth",
        ));
    }
    Ok((u32::try_from(n).unwrap_or(u32::MAX), exact))
}

/// The name of a link walk's option (`depth` or `via`) written in `tree` as a field, if there is
/// one, though not in another walk's parentheses.
fn walk_option_in(tree: &TokenTree) -> Option<&'static str> {
    match tree {
        TokenTree::Atom(Atom::Field(name), _) => match name.as_ref() {
            "depth" => Some("depth"),
            "via" => Some("via"),
            _ => None,
        },
        TokenTree::Atom(_, _) => None,
        // The first child of a comparison is its field, and a query in parentheses after it is
        // another query, with options of its own.
        TokenTree::Cons(
            Op::Equal
            | Op::GreaterThan
            | Op::GreaterThanEqual
            | Op::LessThan
            | Op::LessThanEqual
            | Op::Tilde,
            children,
        ) => children.first().and_then(walk_option_in),
        TokenTree::Cons(_, children) => children.iter().find_map(walk_option_in),
    }
}

/// The terms of `tree` anded together at its top level, as in `a b depth<=2`.
fn and_terms<'a, 'de>(tree: &'a TokenTree<'de>, terms: &mut Vec<&'a TokenTree<'de>>) {
    match tree {
        TokenTree::Cons(Op::And, children) => {
            for child in children {
                and_terms(child, terms);
            }
        }
        TokenTree::Cons(Op::Group, children) if children.len() == 1 => {
            and_terms(&children[0], terms);
        }
        _ => terms.push(tree),
    }
}

/// The valid names for `link_relation`.
const LINK_RELATIONS: [&str; 3] = ["prerequisite", "dependent", "related"];

/// The SQL for the ids of the notes matching `query`, a query in a link's parentheses written
/// after `field_name`.
fn link_query_notes(
    query: &TokenTree,
    field_name: &str,
    context: &EvaluationContext,
) -> Result<String, Error> {
    if matches!(query, TokenTree::Atom(Atom::Nil, _)) {
        return Err(miette!(
            "The parentheses after `{field_name}=` are empty. Write a query in them, as in `{field_name}=(tag=history)`"
        ));
    }
    if tree_has_modifier(query) {
        return Err(miette!(
            "A sort or limit can't go in `{field_name}=(…)`, since it only says which notes are linked"
        ));
    }
    if has_cloze_field(query) {
        return Err(miette!(
            "`c.cloze` can't go in `{field_name}=(…)`, since it is matched after the database query"
        ));
    }
    let mut query_context = EvaluationContext::new(EvaluatorReturnItemType::NoteIds, None);
    query_context.config = Arc::clone(&context.config);
    query.evaluate(&mut query_context)?;
    Ok(query_context.build_query(EvaluatorReturnItemType::NoteIds))
}

/// The name of `nl.relation`, a [`crate::model::LinkRelation`], as `rel:` writes it
const LINK_RELATION_NAME_SQL: &str =
    "(CASE nl.relation WHEN 1 THEN 'dependent' WHEN 2 THEN 'related' ELSE 'prerequisite' END)";

/// The condition that a link of `n` has a relation whose name compares with `value_str`.
fn link_relation_sql(value_str: &str) -> String {
    format!(
        "EXISTS (SELECT 1 FROM note_link nl WHERE nl.parent_note_id = n.id AND {LINK_RELATION_NAME_SQL} {value_str})"
    )
}

/// [`link_walk_sql`] from the note whose id compares with `value_str`, as in `prerequisite_of=gir`.
fn link_walk_from_sql(field: &Field, value_str: &str) -> String {
    link_walk_sql(
        field,
        &format!("SELECT id FROM note WHERE id {value_str}"),
        None,
        None,
    )
}

/// The condition that `n` is reached by following links from the notes `seed` selects
/// (`prerequisite_of`), or reaches them (`dependent_of`), stepping only onto the notes `via`
/// selects, at most `max_depth` steps (or exact depth when `exact` is true).
fn link_walk_sql(
    field: &Field,
    seed: &str,
    via: Option<&str>,
    max_depth: Option<(u32, bool)>,
) -> String {
    // A step goes from a note to one of its prerequisites (`prerequisite_of`) or the other way
    // (`dependent_of`), whichever way the link that makes it points (see `LinkRelation`).
    let (from, to) = match field {
        Field::Note(NoteField::DependentOf) => ("prerequisite_id", "note_id"),
        _ => ("note_id", "prerequisite_id"),
    };
    // A walk inside the seed or `via`, as in `prerequisite_of=(prerequisite_of=(x))`, gets its own
    // name, so the inner one doesn't hide the outer one.
    let nested = seed.matches("WITH RECURSIVE walk").count()
        + via.map_or(0, |via| via.matches("WITH RECURSIVE walk").count());
    let walk = format!("walk{nested}");
    let via = via.map_or_else(String::new, |via| format!(" AND nl.{to} IN ({via})"));
    // With a depth, each note is kept once per depth it is reached at, which ends since depths
    // are bounded. Without one, `UNION` keeps each note once, which ends on cycles too.
    let (columns, first, next, bound, filter) = match max_depth {
        Some((max, exact)) => (
            "id, depth",
            ", 1",
            format!(", {walk}.depth + 1"),
            format!(" AND {walk}.depth < {max}"),
            if exact {
                format!(" WHERE depth = {max}")
            } else {
                String::new()
            },
        ),
        None => ("id", "", String::new(), String::new(), String::new()),
    };
    format!(
        "n.id IN (WITH RECURSIVE {walk}({columns}) AS (\
         SELECT nl.{to}{first} FROM note_prerequisite nl WHERE nl.{from} IN ({seed}) AND nl.{to} IS NOT NULL{via} \
         UNION SELECT nl.{to}{next} FROM {walk} JOIN note_prerequisite nl ON nl.{from} = {walk}.id \
         WHERE nl.{to} IS NOT NULL{via}{bound}) SELECT id FROM {walk}{filter})"
    )
}

/// Whether `tree` has a `sort_by_asc`, `sort_by_desc` or `limit` anywhere.
fn tree_has_modifier(tree: &TokenTree) -> bool {
    match tree {
        TokenTree::Atom(Atom::Field(f), _) => {
            matches!(f.as_ref(), "sort_by_asc" | "sort_by_desc" | "limit")
        }
        TokenTree::Atom(_, _) => false,
        TokenTree::Cons(_, children) => children.iter().any(tree_has_modifier),
    }
}

/// Adds `field_name` (ascending or descending) to `context.order_by`, merging table requirements
/// and placing NULL / unreviewed / new-card values last.
fn apply_sort_field(
    rhs_field_name: &str,
    descending: bool,
    context: &mut EvaluationContext,
) -> Result<(), Error> {
    let target_field = Field::from_str(rhs_field_name)?;
    let order_expr = Field::to_order_by_expr(&target_field, context).map_err(|e| {
        miette!(
            help = format!(
                "The fields that can be sorted are {}",
                sortable_fields().join(", ")
            ),
            "Can't sort by `{rhs_field_name}`, since {e}",
        )
    })?;
    // On note searches, `c.reviewed` uses a note-level correlated subquery (no outer `card c` join).
    let needs_outer_card = !(matches!(
        context.output_type,
        EvaluatorReturnItemType::Notes | EvaluatorReturnItemType::NoteIds
    ) && matches!(target_field, Field::Card(CardField::Reviewed)));
    if needs_outer_card {
        context
            .table_requirements
            .merge(&TableRequirements::analyze_field(target_field.clone()));
    }
    // Items without a value (e.g. new cards for `c.stability`/`c.difficulty`/`c.retrievability`,
    // unreviewed cards for `c.reviewed`/`c.interval`, or untagged/unlinked notes) come last in
    // either sort direction.
    if matches!(
        target_field,
        Field::Card(
            CardField::Reviewed
                | CardField::Interval
                | CardField::Retrievability(_)
                | CardField::Stability
                | CardField::Difficulty
        ) | Field::Note(
            NoteField::Tag
                | NoteField::Keyword
                | NoteField::LinkedToKeyword
                | NoteField::LinkRelation
        )
    ) {
        context.order_by.push(format!("({order_expr}) IS NULL ASC"));
    }
    let dir = if descending { "DESC" } else { "ASC" };
    context.order_by.push(format!("{order_expr} {dir}"));
    Ok(())
}

/// Adds the condition that `field` compares with `value` by `op`. `field_name` is the field as
/// written and `comparison_span` where the comparison is, for errors.
#[expect(clippy::too_many_lines)]
fn evaluate_comparison(
    field: &Field,
    field_name: &str,
    value: &TokenTree,
    context: &mut EvaluationContext,
    op: Op,
    comparison_span: Span,
) -> Result<(), Error> {
    if matches!(value, TokenTree::Cons(..)) {
        return Err(label_error(
            miette!("Expected a value after `{field_name} {op}`, not another comparison"),
            value.span(),
            "unexpected comparison",
        ));
    }
    let field_type = field.get_field_type();
    // Before a flag's name is read, so `c.flag>pinkk` reports the operator.
    if matches!(field, Field::Card(CardField::Flag)) {
        validate_field_operator_types(field, field_name, &field_type, op)
            .map_err(|e| label_error(e, comparison_span, "this comparison"))?;
    }

    let mut value_context = context.child();
    value.evaluate(&mut value_context)?;
    let mut value_type = value_context
        .value_type
        .ok_or_else(|| miette!("Missing value"))?;

    // `today` and `now` are ordinary words unless compared against a date field, so `data~today`
    // still searches for the word.
    let mut relative_date = match value {
        TokenTree::Atom(Atom::RelativeDate(date), _) => Some(date.clone()),
        _ => None,
    };
    if matches!(field_type, FieldType::DateTime)
        && let TokenTree::Atom(Atom::String(s) | Atom::Word(s), _) = value
        && RelativeDate::starts_with_word_anchor(s)
    {
        let date = RelativeDate::parse(s)?;
        value_context.params = vec![date.to_sql(context.zone()?)];
        value_type = FieldType::DateTime;
        relative_date = Some(date);
    }
    // A date-shaped literal (like `2026-10-17` or `2026-10-17T14:30:00Z`) is parsed as a date only
    // when compared against a date field; against text or JSON fields it stays its exact raw text.
    let mut parsed_date_literal = None;
    if let TokenTree::Atom(Atom::DateLiteral(raw), span) = value {
        if matches!(field_type, FieldType::DateTime) {
            if matches!(op, Op::Tilde) {
                return Err(label_error(
                    miette!(
                        help = match field_example(field_name) {
                            Some(example) => {
                                format!("Use `=`, `<`, `<=`, `>` or `>=`, as in `{example}`")
                            }
                            None => "Use `=`, `<`, `<=`, `>` or `>=`".to_string(),
                        },
                        "`{field_name}` holds a date, so it can't use `{op}`",
                    ),
                    comparison_span,
                    "this comparison",
                ));
            }
            let parsed = parse_date(raw).map_err(|e| label_error(e, *span, "this date"))?;
            let zone = context.zone()?;
            value_context.params = vec![match parsed {
                ParsedDate::Date(d) => local_day_start_sql(d, 0, zone),
                ParsedDate::DateTime(dt) => dt.timestamp().to_string(),
                ParsedDate::LocalDateTime(ldt) => {
                    if zone.is_server() {
                        format!(
                            "(SELECT CAST(strftime('%s', '{}', 'utc') AS INTEGER))",
                            ldt.format("%Y-%m-%d %H:%M:%S")
                        )
                    } else {
                        zone.to_utc(ldt).timestamp().to_string()
                    }
                }
            }];
            value_type = FieldType::DateTime;
            parsed_date_literal = Some(parsed);
        } else {
            value_context.params = vec![raw.to_string()];
            value_type = FieldType::String;
        }
    }
    if relative_date.is_some() && matches!(op, Op::Tilde) {
        return Err(miette!(
            "A relative date cannot be used with operator `{}`. Compare it with `=`, `<`, `<=`, `>` or `>=`.",
            op
        ));
    }
    // A month, like `2026-10`, or a year, like `2026`, compared against a date field, as its first
    // day and how many months it lasts.
    let month_or_year = match value {
        _ if !matches!(field_type, FieldType::DateTime) => None,
        TokenTree::Atom(Atom::String(s) | Atom::Word(s), _)
            if s.len() == 7
                && s.char_indices()
                    .all(|(i, c)| if i == 4 { c == '-' } else { c.is_ascii_digit() }) =>
        {
            let month = NaiveDate::parse_from_str(&format!("{s}-01"), "%Y-%m-%d")
                .map_err(|_| miette!("`{s}` is not a month"))?;
            Some((month, 1))
        }
        TokenTree::Atom(Atom::Integer(year), _) if (1000..=9999).contains(year) => {
            i32::try_from(*year)
                .ok()
                .and_then(|year| NaiveDate::from_ymd_opt(year, 1, 1))
                .map(|start| (start, 12))
        }
        _ => None,
    };
    if month_or_year.is_some() {
        value_type = FieldType::DateTime;
    }
    // A day, like `2026-10-17` or `today-1d`, a month or a year compared against a date field
    // stands for the whole local period, so `created_at=2026-10-17` finds notes created any time
    // that day and `created_at=2026` any time that year. Against a text field, it is just the
    // text.
    let period = match (parsed_date_literal, &relative_date, month_or_year) {
        (Some(ParsedDate::Date(_)), _, _) | (_, _, Some(_))
            if matches!(field_type, FieldType::DateTime) && matches!(op, Op::Tilde) =>
        {
            return Err(miette!(
                "A date cannot be used with operator `{}`. Compare it with `=`, `<`, `<=`, `>` or `>=`.",
                op
            ));
        }
        (_, _, Some((start, months))) => {
            let zone = context.zone()?;
            Some((
                local_month_start_sql(start, 0, zone),
                local_month_start_sql(start, months, zone),
            ))
        }
        (Some(ParsedDate::Date(date)), _, _) => {
            let zone = context.zone()?;
            Some((
                local_day_start_sql(date, 0, zone),
                local_day_start_sql(date, 1, zone),
            ))
        }
        (_, Some(date), _) => match date.next_day() {
            Some(next) => {
                let zone = context.zone()?;
                Some((date.to_sql(zone), next.to_sql(zone)))
            }
            None => None,
        },
        _ => None,
    };

    // Card states can be written by name, as in `c.state=review`.
    if matches!(field, Field::Card(CardField::State)) && matches!(value_type, FieldType::String) {
        let name = value_context
            .params
            .pop()
            .ok_or_else(|| miette!("Missing value"))?;
        let state = card_state_from_name(&name).ok_or_else(|| {
            miette!(
                help = format!("The states are {}", card_state_names()),
                "`{name}` is not a card state",
            )
        })?;
        value_context.params.push(state.to_string());
        value_type = FieldType::Integer;
    }
    // The state's name goes in the SQL, so `--explain` shows `c.state = 2 /* review */`.
    if matches!(field, Field::Card(CardField::State))
        && matches!(value_type, FieldType::Integer)
        && let Some(state) = value_context.params.last_mut()
        && let Some((name, _)) = card_states()
            .into_iter()
            .find(|(_, id)| id.to_string() == *state)
    {
        let _ = write!(state, " /* {name} */");
    }

    // Card flags can be written by name (`c.flag=red`) or number (`c.flag=1`).
    if matches!(field, Field::Card(CardField::Flag)) && matches!(value_type, FieldType::String) {
        let name = value_context
            .params
            .pop()
            .ok_or_else(|| miette!("Missing value"))?;
        let flag = crate::model::CardFlag::from_name(&name).ok_or_else(|| {
            miette!(
                help = "The flags are none, red, orange, green, blue, pink, turquoise and purple",
                "`{name}` is not a card flag",
            )
        })?;
        value_context.params.push((flag as u8).to_string());
        value_type = FieldType::Integer;
    }
    if matches!(field, Field::Card(CardField::Flag))
        && matches!(value_type, FieldType::Integer)
        && let Some(flag_str) = value_context.params.last_mut()
        && let Ok(num) = flag_str.parse::<u8>()
        && let Some(flag) = crate::model::CardFlag::from_u8(num)
    {
        let _ = write!(flag_str, " /* {} */", flag.as_str());
    }

    // Link relations are matched case-insensitively and validated for exact `=` comparisons.
    if matches!(field, Field::Note(NoteField::LinkRelation)) && matches!(op, Op::Equal) {
        if matches!(value_type, FieldType::Regex) {
            return Err(miette!(
                "A regex string cannot be used with operator `{}`. Try changing the operator to `{}` or changing the regex string to a string.",
                op,
                Op::Tilde
            ));
        }
        let name = value_context
            .params
            .pop()
            .ok_or_else(|| miette!("Missing value"))?;
        let canonical = LINK_RELATIONS
            .iter()
            .copied()
            .find(|rel| rel.eq_ignore_ascii_case(&name))
            .ok_or_else(|| {
                miette!(
                    help = format!("The link relations are {}", or_list(&LINK_RELATIONS)),
                    "`{name}` is not a link relation",
                )
            })?;
        value_context.params.push(canonical.to_string());
        value_type = FieldType::String;
    }

    // Note ids are written as letters and stored packed, which keeps their order, so a letter id
    // becomes its packed integer and is then compared like any integer. Numbers are rejected, so
    // that an old query like `id>100` cannot silently change meaning.
    if matches!(
        field,
        Field::Note(
            NoteField::Id
                | NoteField::LinkedToNote
                | NoteField::LinkedFromNote
                | NoteField::PrerequisiteOf
                | NoteField::DependentOf
        )
    ) && !matches!(op, Op::Tilde)
    {
        // Validate the operator first so e.g. `linked_to_note>gir` reports the operator error.
        validate_field_operator_types(field, field_name, &field_type, op)
            .map_err(|e| label_error(e, comparison_span, "this comparison"))?;
        let value = value_context
            .params
            .pop()
            .ok_or_else(|| miette!("Missing value"))?;
        if !matches!(value_type, FieldType::String | FieldType::Integer) {
            return Err(miette!("`{value}` is not a note id"));
        }
        let note_id = value.parse::<NoteId>().map_err(|e| miette!("{e}"))?;
        value_context.params.push(note_id.packed().to_string());
        value_type = FieldType::Integer;
    }

    // Special-case sorting keys
    if matches!(field, Field::SortAsc(_) | Field::SortDesc(_)) {
        if !matches!(op, Op::Equal) {
            return Err(miette!(
                "Sorting requires '=' operator, e.g., sort_by_asc=created_at"
            ));
        }
        let rhs = value_context
            .params
            .first()
            .ok_or_else(|| miette!("Missing sort field name"))?
            .clone();
        let descending = matches!(field, Field::SortDesc(_));
        // Several fields, like `sort_by_asc=c.due,c.stability`, sort by each in turn.
        for rhs_field_name in rhs.split(',').map(str::trim) {
            if rhs_field_name.is_empty() {
                return Err(miette!(
                    "Missing a field in `{rhs}`. Separate fields with `,`, as in `sort_by_asc=c.due,c.stability`"
                ));
            }
            apply_sort_field(rhs_field_name, descending, context)?;
        }
        return Ok(());
    }

    // Special-case limit
    if matches!(field, Field::Limit) {
        if !matches!(op, Op::Equal) {
            return Err(miette!("Limit requires '=' operator, e.g., limit=100"));
        }
        if context.limit.is_some() {
            return Err(miette!("limit can only be specified once"));
        }
        let raw_limit = value_context
            .params
            .first()
            .ok_or_else(|| miette!("Missing limit value"))?;
        let limit_i64 = raw_limit
            .parse::<i64>()
            .ok()
            .filter(|&n| n >= 0)
            .ok_or_else(|| miette!("Limit value must be a non-negative integer"))?;
        context.limit = Some(limit_i64.cast_unsigned());
        return Ok(());
    }

    // A goal's cards are its compiled query's, so they are matched by name, with `=` alone.
    if matches!(field, Field::Card(CardField::Goal)) {
        if !matches!(op, Op::Equal) || matches!(value_type, FieldType::Regex) {
            return Err(label_error(
                miette!(
                    help =
                        "As in `goal=may-exam`, or `goal=\"may-exam/prob 1\"` for one of its parts",
                    "`goal` is compared with `=` and a goal's name"
                ),
                comparison_span,
                "this comparison",
            ));
        }
        let name = value_context
            .params
            .pop()
            .ok_or_else(|| miette!("Missing goal name"))?;
        let condition = goal_condition(context.config()?, &name)
            .map_err(|e| label_error(e, value.span(), "this goal"))?;
        context.add_where_clause(condition);
        return Ok(());
    }

    // Ensure field and operator have valid type before generating SQL (so e.g. `created_at~...`
    // or `c.stability~2` reports the operator mismatch cleanly).
    validate_field_operator_types(field, field_name, &field_type, op)
        .map_err(|e| label_error(e, comparison_span, "this comparison"))?;

    // Ensure field and value have the same type
    validate_field_value_types(field_name, &field_type, &value_type, value)
        .map_err(|e| label_error(e, value.span(), &format!("not {}", field_type.describe())))?;

    match op {
        Op::Equal | Op::GreaterThan | Op::GreaterThanEqual | Op::LessThan | Op::LessThanEqual => {
            if matches!(value_type, FieldType::Regex) {
                return Err(miette!(
                    "A regex string cannot be used with operator `{}`. Try changing the operator to `{}` or changing the regex string to a string.",
                    op,
                    Op::Tilde
                ));
            }
            if let Some(mut value_param) = value_context.params.pop() {
                if let Some((start, end)) = &period {
                    value_context.params.push(match op {
                        Op::Equal => format!("BETWEEN {start} AND ({end} - 1)"),
                        Op::GreaterThan => format!(">= {end}"),
                        Op::GreaterThanEqual => format!(">= {start}"),
                        Op::LessThan => format!("< {start}"),
                        Op::LessThanEqual => format!("< {end}"),
                        _ => unreachable!("by the outer match"),
                    });
                } else if matches!(field, Field::Note(NoteField::Tag)) && matches!(op, Op::Equal) {
                    // The tag and its descendants, like `history` and `history:rome`.
                    let name = escape_like(&value_param);
                    value_context.params.push(format!(
                        "(t.name LIKE {} OR t.name LIKE {})",
                        like_pattern(&name),
                        like_pattern(&format!("{name}:%")),
                    ));
                } else if let Field::Card(CardField::Retrievability(at)) = field
                    && let Ok(value) = value_param.parse::<f64>()
                {
                    let elapsed = match at {
                        Some(time) => {
                            let at_sql = point_in_time_sql("c.retrievability", time, context)?;
                            retrievability_elapsed_at_sql(&at_sql)
                        }
                        None => retrievability_elapsed_sql(),
                    };
                    value_context.params.push(format!(
                        "{} {}",
                        card_retrievability_sql(context.config()?, &elapsed),
                        recall_bound(op, value),
                    ));
                } else if matches!(field_type, FieldType::Float)
                    && matches!(op, Op::Equal)
                    && let Ok(value) = value_param.parse::<f64>()
                {
                    // Stored numbers may have passed through `f32`, so `0.9` can be stored as
                    // `0.8999999761581421`. Equal means within a millionth of the value.
                    let tolerance = 1e-6 * value.abs().max(1.0);
                    value_context.params.push(format!(
                        "BETWEEN {} AND {}",
                        value - tolerance,
                        value + tolerance
                    ));
                } else {
                    if matches!(field_type, FieldType::String)
                        || (matches!(field_type, FieldType::Json)
                            && matches!(value_type, FieldType::String))
                    {
                        value_param = sql_string(&value_param);
                    }
                    value_context.params.push(format!("{} {}", op, value_param));
                }
            }
        }
        Op::Tilde => {
            if let Some(value_param) = value_context.params.pop() {
                if matches!(value_type, FieldType::Regex) {
                    // Validate regex syntax up front so invalid patterns return a 400 Search error
                    // with a span (including in `--explain` and `save_search`) instead of a 500
                    // SQLite runtime error.
                    compile_search_regex(&value_param).map_err(|e| {
                        label_error(
                            miette!("Invalid regex `{value_param}`: {e}"),
                            value.span(),
                            "invalid regex",
                        )
                    })?;
                    value_context
                        .params
                        .push(format!("REGEXP {}", sql_string(&value_param)));
                } else {
                    // A value without quotes, like a word or a date, searches the text for words
                    // starting with it, so `cat` finds `cats` but not `concatenate`. In quotes,
                    // it can be anywhere.
                    let word_start = !matches!(value, TokenTree::Atom(Atom::String(_), _))
                        && matches!(
                            field,
                            Field::Note(NoteField::Data) | Field::Card(CardField::Cloze)
                        );
                    value_context.params.push(format!(
                        "REGEXP {}",
                        sql_string(&sql_text_regex(&value_param, word_start))
                    ));
                }
            }
        }
        Op::Group | Op::And | Op::Or | Op::Minus => unreachable!(),
    }
    if matches!(field, Field::Note(NoteField::Tag))
        && !matches!(op, Op::Equal)
        && let Some(last) = value_context.params.pop()
    {
        value_context.params.push(format!("t.name {}", last));
    }
    let value_str = value_context.params.join(" ");

    let sql_condition = match field {
        Field::Card(CardField::WaitingOnLinks) => {
            let config = context.config()?;
            waiting_on_links_condition(&config.queue, Zone::from_config(config), &value_str)
        }
        Field::Card(CardField::Leech) => leech_sql(context.config()?, &value_str),
        _ => field.to_sql_str(&value_str, context)?,
    };
    context.add_where_clause(sql_condition);
    Ok(())
}

/// When the card was last reviewed, or NULL if it never was. Crams and forgets are left out, as in
/// statistics. The `0` is [`ReviewLogKind::Review`].
pub(crate) fn last_rated_sql() -> String {
    "(SELECT MAX(rl.reviewed_at) FROM review_log rl WHERE rl.card_id = c.id AND rl.kind = 0)"
        .to_string()
}

/// How many times the card was reviewed, leaving out crams.
pub(crate) fn reps_sql() -> String {
    format!(
        "(SELECT COUNT(*) FROM review_log rl WHERE rl.card_id = c.id AND rl.kind = {})",
        ReviewLogKind::Review as u8
    )
}

/// How many times the card lapsed, counted like the scheduler's `lapses`.
pub(crate) fn lapses_sql() -> String {
    format!(
        "(SELECT COUNT(*) FROM review_log rl WHERE rl.card_id = c.id AND {})",
        lapse_sql("rl")
    )
}

/// The SQL of `c.leech` compared with `value_str`: whether the card lapsed at least
/// [`crate::config::LeechConfig::lapses_threshold`] times, the cards
/// [`crate::schedulers::SrsScheduler::get_leeches`] lists, and the suspended and buried ones too.
/// The condition that the card is one of the goal `name` of `config`'s, or of its part, as in
/// `may-exam/prob 1`: a goal's name, then `/` and one of its parts' names. Names are matched
/// exactly, but a goal's name is tried whole first, so a goal named with a `/` is found too.
///
/// The goal's query is the one the settings compiled, so a query of the settings can't use
/// `goal`: they are compiled before the goals are.
fn goal_condition(config: &SparesExternalConfig, name: &str) -> Result<String, Error> {
    let names = || config.goals.keys().map(String::as_str).collect::<Vec<_>>();
    let found = config
        .goals
        .get_key_value(name)
        .map(|(goal_name, goal)| (goal_name, goal, None))
        .or_else(|| {
            let (goal, part) = name.rsplit_once('/')?;
            let (goal_name, found) = config.goals.get_key_value(goal)?;
            Some((goal_name, found, Some(part)))
        });
    let (goal_name, goal, part) = found.ok_or_else(|| {
        miette!(
            help = if config.goals.is_empty() {
                "Goals are `[goals.<name>]` tables of the settings (`spares config edit`)"
                    .to_string()
            } else {
                format!("The goals are {}", or_list(&names()))
            },
            "No goal is named `{name}`"
        )
    })?;
    let sql = match part {
        None => goal.query_sql.clone(),
        Some(part) => {
            let index = goal.parts.get_index_of(part).ok_or_else(|| {
                let parts = goal.parts.keys().map(String::as_str).collect::<Vec<_>>();
                miette!(
                    help = if parts.is_empty() {
                        format!("`{goal_name}` has no parts")
                    } else {
                        format!("The parts of `{goal_name}` are {}", or_list(&parts))
                    },
                    "Goal `{goal_name}` has no part `{part}`"
                )
            })?;
            goal.part_sql(index)
        }
    };
    if sql.is_empty() {
        return Err(miette!(
            "`goal` can't be used in the settings' own queries, which are read before the goals"
        ));
    }
    Ok(format!("c.id IN ({sql})"))
}

fn leech_sql(config: &SparesExternalConfig, value_str: &str) -> String {
    let threshold = config.leech.lapses_threshold;
    let leech = format!("{} >= {threshold}", lapses_sql());
    if value_str.contains("false") {
        format!("NOT ({leech})")
    } else {
        format!("({leech})")
    }
}

/// Days from the card's last review to when it is due, as in statistics, or NULL for a new card.
pub(crate) fn interval_sql() -> String {
    format!(
        "(CASE WHEN c.state != {} THEN (c.due - {}) / 86400.0 END)",
        NEW_CARD_STATE,
        last_rated_sql()
    )
}

/// SQL for the retrievability of the card now, as [`card_retrievability_sql`] describes.
fn retrievability_sql(config: &SparesExternalConfig) -> String {
    card_retrievability_sql(config, &retrievability_elapsed_sql())
}

/// Seconds from the card's last review to `at`, SQL for a Unix time, for
/// [`card_retrievability_sql`]. A time before the last review counts as the review itself.
fn retrievability_elapsed_at_sql(at: &str) -> String {
    format!("MAX(({at}) - {}, 0)", last_rated_sql())
}

/// The SQL for the Unix time written in `field`'s brackets, like the `2027-05-01` of
/// `c.retrievability[2027-05-01]`: a date stands for the start of that local day, and a time or a
/// relative date like `now+30d` or `today+30d` for itself (`today` is the start of today).
fn point_in_time_sql(
    field: &str,
    time: &str,
    context: &EvaluationContext,
) -> Result<String, Error> {
    let invalid = || {
        miette!(
            help = format!(
                "Write a date or a time in the brackets, as in `{field}[2027-05-01]` or `{field}[today+30d]`"
            ),
            "`{field}[{time}]` doesn't say when",
        )
    };
    if time.starts_with(['<', '>', '=', '!']) {
        return Err(invalid());
    }
    // `c.reviewed>=time` compiles to `rl.reviewed_at >= <the start of the time>`.
    let condition = review_time_sql(field, &format!(">={time}"), context).map_err(|_| invalid())?;
    condition
        .strip_prefix("rl.reviewed_at >= ")
        .map(str::to_string)
        .ok_or_else(invalid)
}

/// Seconds since the card's last review, clamped to at least 0 (so future-dated reviews from clock
/// skew don't produce negative elapsed time), for [`card_retrievability_sql`].
fn retrievability_elapsed_sql() -> String {
    format!(
        "MAX(CAST(strftime('%s', 'now') AS INTEGER) - {}, 0)",
        last_rated_sql()
    )
}

/// The comparison of a card's retrievability with `value` by `op`. Equal is within a millionth,
/// as for other numbers.
fn recall_bound(op: Op, value: f64) -> String {
    match op {
        Op::GreaterThan => format!("> {value:?}"),
        Op::GreaterThanEqual => format!(">= {value:?}"),
        Op::LessThan => format!("< {value:?}"),
        Op::LessThanEqual => format!("<= {value:?}"),
        _ => {
            let tolerance = 1e-6 * value.abs().max(1.0);
            format!(
                "BETWEEN {:?} AND {:?}",
                value - tolerance,
                value + tolerance
            )
        }
    }
}

/// Whether the card has a rating in a review, which compares with `value_str` if there is one,
/// at the time written in `range`, like the `>=today-7d` of `c.rated[>=today-7d]`. Crams are left
/// out, since the card's schedule is not based on them. A rating compared with a value is one of
/// a scheduler that measures recall: a read-only card's Seen is not an Again, though both are 1.
fn rated_sql(
    value_str: Option<&str>,
    range: Option<&str>,
    context: &EvaluationContext,
) -> Result<String, Error> {
    let mut sql = format!(
        "EXISTS (SELECT 1 FROM review_log rl WHERE rl.card_id = c.id AND rl.kind = {}",
        ReviewLogKind::Review as u8
    );
    if let Some(value_str) = value_str {
        let _ = write!(
            sql,
            " AND rl.rating {value_str} AND rl.scheduler_name IN ({})",
            crate::schedulers::recall_schedulers_sql()
        );
    }
    if let Some(range) = range {
        let _ = write!(sql, " AND {}", review_time_sql("c.rated", range, context)?);
    }
    sql.push(')');
    Ok(sql)
}

/// Whether the card's due date was moved later without a review, by a
/// [`ReviewLogKind::Reschedule`] row, at the time written in `range`, like the `today` of
/// `c.postponed[today]`, if there is one. `EXISTS` is never NULL, so `-c.postponed` matches the
/// cards that never were.
fn postponed_sql(
    is_true: bool,
    range: Option<&str>,
    context: &EvaluationContext,
) -> Result<String, Error> {
    let mut sql = format!(
        "EXISTS (SELECT 1 FROM review_log rl WHERE rl.card_id = c.id AND rl.kind = {} \
         AND json_extract(rl.custom_data, '$.due') > json_extract(rl.custom_data, '$.previous_due')",
        ReviewLogKind::Reschedule as u8
    );
    if let Some(range) = range {
        let _ = write!(
            sql,
            " AND {}",
            review_time_sql("c.postponed", range, context)?
        );
    }
    sql.push(')');
    Ok(if is_true { sql } else { format!("NOT {sql}") })
}

/// Parses the date comparison inside brackets like `c.rated[>=today-7d]` or `c.postponed[!=today]`
/// into a synthetic `c.reviewed<op><value>` tree.
fn parse_bracket_time_tree(range: &str) -> Result<TokenTree<'static>, ()> {
    let written = if range.starts_with("!=") || range.starts_with(['<', '>', '=']) {
        format!("c.reviewed{range}")
    } else {
        format!("c.reviewed={range}")
    };
    let parsed = Parser::new(&written).parse_expression().map_err(|_| ())?;
    Ok(clone_owned_tree(&parsed))
}

fn clone_owned_tree(tree: &TokenTree<'_>) -> TokenTree<'static> {
    match tree {
        TokenTree::Atom(atom, span) => TokenTree::Atom(
            match atom {
                Atom::Field(s) => Atom::Field(std::borrow::Cow::Owned(s.to_string())),
                Atom::String(s) => Atom::String(std::borrow::Cow::Owned(s.to_string())),
                Atom::Word(s) => Atom::Word(std::borrow::Cow::Owned(s.to_string())),
                Atom::Integer(n) => Atom::Integer(*n),
                Atom::Float(n) => Atom::Float(*n),
                Atom::Boolean(b) => Atom::Boolean(*b),
                Atom::DateLiteral(s) => Atom::DateLiteral(std::borrow::Cow::Owned(s.to_string())),
                Atom::RelativeDate(d) => Atom::RelativeDate(d.clone()),
                Atom::Regex(s) => Atom::Regex(std::borrow::Cow::Owned(s.to_string())),
                Atom::Nil => Atom::Nil,
            },
            *span,
        ),
        TokenTree::Cons(op, children) => {
            TokenTree::Cons(*op, children.iter().map(clone_owned_tree).collect())
        }
    }
}

/// The condition on when a review log row was that is written in `range`, the brackets of
/// `field[…]`, like `c.rated[…]`: a comparison with a date, like `>=today-7d`, `!=today`, or a
/// date, which means the row was in it, like `2026-10`. Dates work as they do for other date fields.
fn review_time_sql(
    field: &str,
    range: &str,
    parent_context: &EvaluationContext,
) -> Result<String, Error> {
    let shown = format!("{field}[{range}]");
    let invalid = || {
        miette!(
            help = format!(
                "Write a date in the brackets, or a comparison with one, as in `{field}[today]` or `{field}[>=today-7d]`"
            ),
            "`{shown}` doesn't say when it was",
        )
    };
    let tree = parse_bracket_time_tree(range).map_err(|()| invalid())?;
    let (negate, inner) = match &tree {
        TokenTree::Cons(Op::Minus, children) if children.len() == 1 => (true, &children[0]),
        other => (false, other),
    };
    let TokenTree::Cons(
        op
        @ (Op::Equal | Op::GreaterThan | Op::GreaterThanEqual | Op::LessThan | Op::LessThanEqual),
        children,
    ) = inner
    else {
        return Err(invalid());
    };
    let [_, value] = children.as_slice() else {
        return Err(invalid());
    };
    let mut context = parent_context.child();
    evaluate_comparison(
        &Field::Card(CardField::ReviewedAt),
        &shown,
        value,
        &mut context,
        *op,
        Span::default(),
    )
    // Places in `written` aren't places in the query, so the caller marks the brackets instead.
    .map_err(|e| match e.help() {
        Some(help) => miette!(
            help = help.to_string(),
            "{}",
            e.chain().last().unwrap_or(&*e)
        ),
        None => miette!("{}", e.chain().last().unwrap_or(&*e)),
    })?;
    let clause = context.where_clauses.pop().ok_or_else(invalid)?;
    Ok(if negate {
        format!("NOT ({clause})")
    } else {
        clause
    })
}

/// The SQL of `c.waiting_on_links` compared with `value_str`: the cards that
/// [`QueueConfig::new_after_linked_notes`] and [`QueueConfig::reviews_after_linked_notes`] hold
/// back today, so `true` matches nothing while both are off.
pub(crate) fn waiting_on_links_condition(
    queue: &QueueConfig,
    zone: Zone,
    value_str: &str,
) -> String {
    let (_, card_due_limit) = get_start_end_local_date(&Utc::now(), zone);
    let waiting = waiting_on_links(queue, card_due_limit, None).unwrap_or_else(|| "0".to_string());
    if value_str.contains("false") {
        format!("NOT {waiting}")
    } else {
        waiting
    }
}

/// A condition extracted from a `c.cloze ~ ...` or `c.cloze = ...` term (possibly negated) for
/// in-memory matching.
enum ClozeMatchKind {
    Regex(Arc<regex::Regex>),
    Exact(String),
}

struct ClozeCondition {
    kind: ClozeMatchKind,
    negated: bool,
}

impl ClozeCondition {
    fn matches(&self, text: &str) -> bool {
        let matched = match &self.kind {
            ClozeMatchKind::Regex(re) => re.is_match(text),
            ClozeMatchKind::Exact(expected) => text == expected,
        };
        if self.negated { !matched } else { matched }
    }
}

/// Base letters and the accented letters that `~` finds them with, so `cafe` finds `café`.
/// Upper case letters are matched by ignoring case. Includes Latin (including Vietnamese
/// precomposed vowels), Greek tonos/dialytika, and Cyrillic (`ё`, `й`, `ѓ`, `ќ`).
const ACCENTED_LETTERS: [(char, &str); 30] = [
    ('a', "àáâãäåāăąạảấầẩẫậắằẳẵặ"),
    ('c', "çćĉċč"),
    ('d', "ďđ"),
    ('e', "èéêëēĕėęěẹẻẽếềểễệ"),
    ('g', "ĝğġģ"),
    ('h', "ĥħ"),
    ('i', "ìíîïĩīĭįıịỉ"),
    ('j', "ĵ"),
    ('k', "ķ"),
    ('l', "ĺļľŀł"),
    ('n', "ñńņňŉ"),
    ('o', "òóôõöøōŏőọỏốồổỗộớờởỡợ"),
    ('r', "ŕŗř"),
    ('s', "śŝşšș"),
    ('t', "ţťŧț"),
    ('u', "ùúûüũūŭůűųụủứừửữự"),
    ('w', "ŵ"),
    ('y', "ýÿŷỳỵỷỹ"),
    ('z', "źżž"),
    // Greek
    ('α', "ά"),
    ('ε', "έ"),
    ('η', "ή"),
    ('ι', "ίϊΐ"),
    ('ο', "ό"),
    ('υ', "ύϋΰ"),
    ('ω', "ώ"),
    // Cyrillic
    ('е', "ё"),
    ('и', "й"),
    ('г', "ѓ"),
    ('к', "ќ"),
];

/// [`text_regex`] for SQLite's `REGEXP`, which is much faster without `\b`: the `regex` crate can't
/// run a Unicode `\b` on its fast engines, so `~electron` took a second over a few thousand notes.
/// `\b` before a word character is the start of the text or a character that isn't one, as
/// `(?:^|\W)` says, since `\b` and `\W` agree on what a word character is. This only says
/// whether a note matches; where the match is would include the character before it. Text that
/// may not start with a word character, like `²`, keeps `\b`.
fn sql_text_regex(text: &str, word_start: bool) -> String {
    let pattern = text_regex(text, word_start);
    let starts_with_word_char = strip_combining_marks(text)
        .starts_with(|c: char| c.is_alphabetic() || c.is_ascii_digit() || c == '_');
    match pattern.strip_prefix("(?i)\\b") {
        Some(rest) if starts_with_word_char => format!("(?i)(?:^|\\W){rest}"),
        _ => pattern,
    }
}

/// Decomposes `text` with NFD and strips combining marks, so queries written with combining
/// accents (e.g. macOS NFD `cafe\u{0301}`) match both precomposed (`café`) and unaccented (`cafe`)
/// text.
fn strip_combining_marks(text: &str) -> String {
    text.nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .collect()
}

/// A regex that finds `text` anywhere, or with `word_start` only at the start of a word, ignoring
/// case and accents in any script, so `cafe` and `CAFÉ` (NFC or NFD) both find `Café`. An accent
/// written as its own combining character is ignored in both the query and the target text.
fn text_regex(text: &str, word_start: bool) -> String {
    let normalized = strip_combining_marks(text);
    let mut pattern = String::from("(?i)");
    if word_start && normalized.starts_with(|c: char| c.is_alphanumeric() || c == '_') {
        pattern.push_str("\\b");
    }
    for c in normalized.chars() {
        let lower = c.to_lowercase().next().unwrap_or(c);
        let accented = ACCENTED_LETTERS
            .iter()
            .find(|(base, variants)| *base == lower || variants.contains(lower));
        if let Some((base, variants)) = accented {
            let _ = write!(pattern, "[{base}{variants}]\\p{{M}}*");
        } else if c.is_alphanumeric() {
            pattern.push(c);
            pattern.push_str("\\p{M}*");
        } else {
            if "\\.+*?()|[]{}^$#&-~".contains(c) {
                pattern.push('\\');
            }
            pattern.push(c);
        }
    }
    pattern
}

/// The raw text of an atom when used as a text value (e.g. `data~2024`, `c.cloze~2026-10-17`,
/// `tag=true`), or `None` for regexes, relative dates, fields, and nil.
fn atom_as_text(atom: &Atom<'_>) -> Option<(String, bool)> {
    match atom {
        Atom::String(s) => Some((s.to_string(), false)),
        Atom::Word(s) | Atom::DateLiteral(s) => Some((s.to_string(), true)),
        Atom::Integer(n) => Some((n.to_string(), true)),
        Atom::Float(n) => Some((n.to_string(), true)),
        Atom::Boolean(b) => Some((b.to_string(), true)),
        _ => None,
    }
}

/// The regexes of what `query` searches the note's text for, to mark where a note matches: its
/// words, quoted text and regexes compared with `data` by `~`. Terms under `-`, and in the query of
/// a link like `linked_to_note=(verb)`, are left out, since the note need not contain them. A query
/// that can't be parsed has none.
pub(crate) fn text_patterns(query: &str) -> Vec<String> {
    let Ok(tree) = Parser::new(query).parse_expression() else {
        return Vec::new();
    };
    text_terms(&tree)
        .into_iter()
        .filter_map(|term| match term {
            Atom::Regex(r) => Some(r.to_string()),
            other => atom_as_text(other).map(|(s, word_start)| text_regex(&s, word_start)),
        })
        .collect()
}

/// The words, quoted text and regexes that `tree` compares with `data` by `~`, leaving out those
/// under `-` and in the query of a link. See [`text_patterns`].
fn text_terms<'a, 'de>(tree: &'a TokenTree<'de>) -> Vec<&'a Atom<'de>> {
    fn collect<'a, 'de>(tree: &'a TokenTree<'de>, terms: &mut Vec<&'a Atom<'de>>) {
        match tree {
            TokenTree::Cons(Op::Tilde, children) => {
                if let [
                    TokenTree::Atom(Atom::Field(field), _),
                    TokenTree::Atom(value, _),
                ] = children.as_slice()
                    && matches!(Field::from_str(field), Ok(Field::Note(NoteField::Data)))
                {
                    terms.push(value);
                }
            }
            TokenTree::Cons(Op::And | Op::Or | Op::Group, children) => {
                for child in children {
                    collect(child, terms);
                }
            }
            _ => {}
        }
    }
    let mut terms = Vec::new();
    collect(tree, &mut terms);
    terms
}

/// The `ORDER BY` term that puts the notes that best match the words first, from the `note_rank`
/// table that [`relevance_cte`] makes. A note the index doesn't match, as when a quoted text is in
/// the middle of a word, comes after those it does.
const RELEVANCE_ORDER: &str =
    "IFNULL((SELECT rank FROM note_rank WHERE note_rank.id = n.id), 0) ASC";

/// The `WITH` clause that ranks the notes matching `words`, an FTS5 query from
/// [`relevance_match`], by FTS5's `bm25` over the `note_fts` index, with a word in a note's keywords
/// counting double. The ranks are worked out once, since `bm25` in a subquery for each result
/// reads every matching note again, which took seconds for a common word.
fn relevance_cte(words: &str) -> String {
    format!(
        "WITH note_rank AS MATERIALIZED (SELECT rowid AS id, bm25(note_fts, 1.0, 2.0) AS rank FROM note_fts WHERE note_fts MATCH {words}) "
    )
}

/// The FTS5 query, as an SQL string, for the words and quoted text `tree` searches for, to rank
/// notes by. `None` when it searches for none. Each is a phrase whose last word may start a longer
/// one, and the more of them a note has, the better it ranks.
fn relevance_match(tree: &TokenTree) -> Option<String> {
    let phrases = text_terms(tree)
        .into_iter()
        .filter_map(|term| {
            let (s, _) = atom_as_text(term)?;
            let words = s
                .split(|c: char| !c.is_alphanumeric())
                .filter(|word| !word.is_empty())
                .collect::<Vec<_>>();
            (!words.is_empty()).then(|| format!("\"{}\"*", words.join(" ")))
        })
        .collect::<Vec<_>>();
    if phrases.is_empty() {
        return None;
    }
    Some(sql_string(&phrases.join(" OR ")))
}

/// The most places [`text_matches`] marks in one text.
const MAX_TEXT_MATCHES: usize = 200;

/// Where `text` matches any of `patterns`, as starts and ends in UTF-16 code units, in order, with
/// overlapping and touching matches merged. An invalid pattern matches nothing.
pub(crate) fn text_matches(patterns: &[String], text: &str) -> Vec<(usize, usize)> {
    let mut ranges = patterns
        .iter()
        .filter_map(|pattern| compile_search_regex(pattern).ok())
        .flat_map(|regex| {
            regex
                .find_iter(text)
                .filter(|m| !m.range().is_empty())
                .take(MAX_TEXT_MATCHES)
                .map(|m| m.range())
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    ranges.sort_by_key(|range| range.start);
    let mut merged: Vec<std::ops::Range<usize>> = Vec::new();
    for range in ranges {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged.truncate(MAX_TEXT_MATCHES);
    // Byte offsets to UTF-16 ones, counting up through the text once
    let (mut byte, mut utf16) = (0, 0);
    let mut to_utf16 = |offset: usize| {
        utf16 += text[byte..offset].encode_utf16().count();
        byte = offset;
        utf16
    };
    merged
        .into_iter()
        .map(|range| (to_utf16(range.start), to_utf16(range.end)))
        .collect()
}

/// Removes top-level `limit=N` modifiers from `tree` (leaving any inside nested `Op::Group`
/// branches intact) so cloze candidate SQL queries do not prematurely apply `LIMIT` before
/// in-memory cloze filtering.
fn strip_top_level_limit<'de>(tree: &TokenTree<'de>) -> (TokenTree<'de>, Option<TokenTree<'de>>) {
    match tree {
        TokenTree::Cons(Op::Equal, children)
            if matches!(
                children.first(),
                Some(TokenTree::Atom(Atom::Field(f), _)) if f.as_ref() == "limit"
            ) =>
        {
            (
                TokenTree::Atom(Atom::Nil, Span::default()),
                Some(tree.clone()),
            )
        }
        TokenTree::Cons(Op::And, children) => {
            let mut kept = Vec::new();
            let mut stripped = None;
            for child in children {
                let (c, lim) = strip_top_level_limit(child);
                if lim.is_some() {
                    stripped = lim;
                }
                if !matches!(c, TokenTree::Atom(Atom::Nil, _)) {
                    kept.push(c);
                }
            }
            let out = match kept.len() {
                0 => TokenTree::Atom(Atom::Nil, Span::default()),
                1 => kept.pop().expect("one"),
                _ => TokenTree::Cons(Op::And, kept),
            };
            (out, stripped)
        }
        other => (other.clone(), None),
    }
}

/// Pushes `Op::Minus` inward via De Morgan's laws whenever a negated subtree contains `c.cloze`,
/// so every `c.cloze` comparison sits directly at a leaf (possibly wrapped in a single `Op::Minus`)
/// before converting to DNF. Subtrees without `c.cloze` keep `Op::Minus` intact for SQL.
fn push_cloze_negations(tree: TokenTree<'_>, negated: bool) -> TokenTree<'_> {
    if !has_cloze_field(&tree) {
        return if negated {
            TokenTree::Cons(Op::Minus, vec![tree])
        } else {
            tree
        };
    }
    match tree {
        TokenTree::Cons(Op::Minus, mut children) if children.len() == 1 => {
            push_cloze_negations(children.remove(0), !negated)
        }
        TokenTree::Cons(Op::Group, mut children) if children.len() == 1 => {
            push_cloze_negations(children.remove(0), negated)
        }
        TokenTree::Cons(Op::And, children) => {
            let new_op = if negated { Op::Or } else { Op::And };
            TokenTree::Cons(
                new_op,
                children
                    .into_iter()
                    .map(|c| push_cloze_negations(c, negated))
                    .collect(),
            )
        }
        TokenTree::Cons(Op::Or, children) => {
            let new_op = if negated { Op::And } else { Op::Or };
            TokenTree::Cons(
                new_op,
                children
                    .into_iter()
                    .map(|c| push_cloze_negations(c, negated))
                    .collect(),
            )
        }
        other => {
            if negated {
                TokenTree::Cons(Op::Minus, vec![other])
            } else {
                other
            }
        }
    }
}

/// Converts a `TokenTree` to Disjunctive Normal Form (a `Vec` of conjunctions).
///
/// Each element of the returned `Vec` is an AND-conjunction (a tree whose top-level
/// operator is `And` or a single literal). The union of all conjunctions is
/// semantically equivalent to the original tree.
///
/// This is used so that `c.cloze` post-filtering can be applied per-conjunction,
/// preserving correct AND/OR semantics across compound queries.
const MAX_DNF_CONJUNCTS: usize = 256;

fn to_dnf(tree: TokenTree<'_>) -> Result<Vec<TokenTree<'_>>, String> {
    match tree {
        // A limited group compiles to its own subquery, so distributing into it would change
        // which items its limit keeps.
        TokenTree::Cons(Op::Group, _) if tree_has_limit(&tree) => Ok(vec![tree]),
        TokenTree::Cons(Op::Or, children) => {
            // Each child is its own set of disjuncts — collect them all.
            let mut out = Vec::new();
            for child in children {
                let disjuncts = to_dnf(child)?;
                if out.len().saturating_add(disjuncts.len()) > MAX_DNF_CONJUNCTS {
                    return Err(format!(
                        "Query with `c.cloze` expands to more than {MAX_DNF_CONJUNCTS} OR branches; simplify it."
                    ));
                }
                out.extend(disjuncts);
            }
            Ok(out)
        }
        TokenTree::Cons(Op::And | Op::Group, children) => {
            // Distribute AND over the disjuncts of each child (cross-product).
            let mut conjuncts: Vec<Vec<TokenTree<'_>>> = vec![vec![]];
            for child in children {
                let child_disjuncts = to_dnf(child)?;
                if conjuncts.len().saturating_mul(child_disjuncts.len()) > MAX_DNF_CONJUNCTS {
                    return Err(format!(
                        "Query with `c.cloze` expands to more than {MAX_DNF_CONJUNCTS} OR branches; simplify it."
                    ));
                }
                conjuncts = conjuncts
                    .into_iter()
                    .flat_map(|conj| {
                        child_disjuncts.iter().map(move |cd| {
                            let mut new_conj = conj.clone();
                            new_conj.push(cd.clone());
                            new_conj
                        })
                    })
                    .collect();
            }
            Ok(conjuncts
                .into_iter()
                .map(|mut conj| {
                    if conj.len() == 1 {
                        conj.remove(0)
                    } else {
                        TokenTree::Cons(Op::And, conj)
                    }
                })
                .collect())
        }
        // Atoms and all other Cons nodes (comparisons, Minus) are literals.
        other => Ok(vec![other]),
    }
}

/// Fails if the query refers to a note or card that doesn't exist, as in `note[gir].created_at`
/// or `c.rated[>=note[gir].created_at]`. Comparing against a missing item would otherwise match
/// nothing, with no hint why.
async fn check_references_exist(
    query: &str,
    tree: &TokenTree<'_>,
    db: &SqlitePool,
) -> Result<(), crate::Error> {
    fn collect(tree: &TokenTree<'_>, dates: &mut Vec<(RelativeDate, Span)>) {
        match tree {
            TokenTree::Atom(Atom::RelativeDate(date), span) => dates.push((date.clone(), *span)),
            TokenTree::Atom(Atom::Field(name), span) => {
                if let Ok(Field::Card(
                    CardField::Rated(Some(range))
                    | CardField::Postponed(Some(range))
                    | CardField::Retrievability(Some(range)),
                )) = Field::from_str(name)
                    && let Ok(bracket_tree) = parse_bracket_time_tree(&range)
                {
                    let mut inner = Vec::new();
                    collect(&bracket_tree, &mut inner);
                    // Report the span of the enclosing field in the user's query.
                    dates.extend(inner.into_iter().map(|(d, _)| (d, *span)));
                }
            }
            TokenTree::Atom(_, _) => {}
            TokenTree::Cons(_, children) => {
                for child in children {
                    collect(child, dates);
                }
            }
        }
    }
    let mut dates = Vec::new();
    collect(tree, &mut dates);
    for (date, span) in dates {
        let (table, id, shown_id) = match date.anchor {
            Anchor::Note(id, _) => ("note", id.packed(), id.to_string()),
            Anchor::Card(id, _) => ("card", id, id.to_string()),
            Anchor::Today | Anchor::Now => continue,
        };
        let exists: bool = sqlx::query_scalar(AssertSqlSafe(format!(
            "SELECT EXISTS (SELECT 1 FROM {table} WHERE id = ?)"
        )))
        .bind(id)
        .fetch_one(db)
        .await
        .map_err(|e| crate::Error::Sqlx { source: e })?;
        if !exists {
            return Err(search_error(query)(label_error(
                miette!("`{date}` refers to {table} `{shown_id}`, which doesn't exist"),
                span,
                &format!("no such {table}"),
            )));
        }
    }
    Ok(())
}

/// Returns true if the token tree contains a `limit` field anywhere.
pub(crate) fn tree_has_limit(tree: &TokenTree) -> bool {
    match tree {
        TokenTree::Atom(Atom::Field(f), _) => f.as_ref() == "limit",
        TokenTree::Atom(_, _) => false,
        TokenTree::Cons(_, children) => children.iter().any(tree_has_limit),
    }
}

/// Whether `tree` uses a field that reads notes' positions (see [`crate::api::note_position`]),
/// to compare or to sort by, as in `sort_by_asc=c.due,position` or `sort_by_asc="position"`.
fn field_reads_positions(name: &str) -> bool {
    name.split(',').any(|part| {
        Field::from_str(part.trim()).is_ok_and(|f| {
            matches!(
                f,
                Field::Card(CardField::WaitingOnLinks)
                    | Field::Note(NoteField::Position | NoteField::InLinkCycle)
            )
        })
    })
}

fn reads_positions(tree: &TokenTree) -> bool {
    match tree {
        TokenTree::Atom(Atom::Field(f) | Atom::Word(f) | Atom::String(f), _) => {
            field_reads_positions(f)
        }
        TokenTree::Cons(_, children) => children.iter().any(reads_positions),
        TokenTree::Atom(_, _) => false,
    }
}

/// Works out notes' positions again if `tree` (or `extra_sort`) reads them and they changed.
async fn ensure_positions_if_read(
    tree: &TokenTree<'_>,
    extra_sort: Option<&str>,
    db: &SqlitePool,
) -> Result<(), crate::Error> {
    let reads = reads_positions(tree) || extra_sort.is_some_and(field_reads_positions);
    if !reads && !has_goal_field(tree) {
        return Ok(());
    }
    let config = read_external_config()?;
    // A goal's compiled query reads them if its own search does, as with `c.waiting_on_links`.
    if !reads
        && !config.goals.values().any(|goal| {
            std::iter::once(&goal.query_sql)
                .chain(&goal.part_sqls)
                .any(|sql| sql.contains("note_position"))
        })
    {
        return Ok(());
    }
    crate::api::note_position::ensure_note_positions_in(db, &config.queue).await
}

fn has_goal_field(tree: &TokenTree) -> bool {
    match tree {
        TokenTree::Atom(Atom::Field(f), _) => {
            Field::from_str(f).is_ok_and(|f| matches!(f, Field::Card(CardField::Goal)))
        }
        TokenTree::Cons(_, children) => children.iter().any(has_goal_field),
        TokenTree::Atom(_, _) => false,
    }
}

fn has_cloze_field(tree: &TokenTree) -> bool {
    match tree {
        TokenTree::Atom(Atom::Field(f), _) => {
            Field::from_str(f).is_ok_and(|f| matches!(f, Field::Card(CardField::Cloze)))
        }
        TokenTree::Cons(_, children) => children.iter().any(has_cloze_field),
        TokenTree::Atom(_, _) => false,
    }
}

/// Whether `tree` is directly a `c.cloze ~ ...` or `c.cloze = ...` comparison.
fn is_cloze_comparison(tree: &TokenTree) -> bool {
    matches!(
        tree,
        TokenTree::Cons(Op::Tilde | Op::Equal, children)
            if matches!(
                children.first(),
                Some(TokenTree::Atom(Atom::Field(f), _))
                    if Field::from_str(f).is_ok_and(|f| matches!(f, Field::Card(CardField::Cloze)))
            )
    )
}

/// Extracts all `c.cloze` conditions (positive and negated, `~` and `=`) from a DNF conjunction.
fn extract_cloze_conditions(tree: &TokenTree) -> Result<Vec<ClozeCondition>, Error> {
    fn collect(
        tree: &TokenTree,
        negated: bool,
        out: &mut Vec<ClozeCondition>,
    ) -> Result<(), Error> {
        match tree {
            TokenTree::Cons(Op::Minus, children) if children.len() == 1 => {
                collect(&children[0], !negated, out)
            }
            TokenTree::Cons(op @ (Op::Tilde | Op::Equal), children) if children.len() == 2 => {
                let is_cloze = matches!(
                    &children[0],
                    TokenTree::Atom(Atom::Field(f), _)
                    if Field::from_str(f).is_ok_and(|f| matches!(f, Field::Card(CardField::Cloze)))
                );
                if is_cloze {
                    let kind = match (op, &children[1]) {
                        (Op::Tilde, TokenTree::Atom(Atom::Regex(r), span)) => {
                            let re = compile_search_regex(r).map_err(|e| {
                                label_error(
                                    miette!("Invalid regex `{r}`: {e}"),
                                    *span,
                                    "invalid regex",
                                )
                            })?;
                            ClozeMatchKind::Regex(re)
                        }
                        (Op::Tilde, TokenTree::Atom(atom, _)) => {
                            if let Some((text, word_start)) = atom_as_text(atom) {
                                let re = compile_search_regex(&text_regex(&text, word_start))
                                    .map_err(|e| miette!("Invalid regex: {e}"))?;
                                ClozeMatchKind::Regex(re)
                            } else {
                                return Ok(());
                            }
                        }
                        (Op::Equal, TokenTree::Atom(atom, _)) => {
                            if let Some((text, _)) = atom_as_text(atom) {
                                ClozeMatchKind::Exact(text)
                            } else {
                                return Ok(());
                            }
                        }
                        _ => return Ok(()),
                    };
                    out.push(ClozeCondition { kind, negated });
                    return Ok(());
                }
                for child in children {
                    collect(child, negated, out)?;
                }
                Ok(())
            }
            TokenTree::Cons(_, children) => {
                for child in children {
                    collect(child, negated, out)?;
                }
                Ok(())
            }
            TokenTree::Atom(_, _) => Ok(()),
        }
    }
    let mut out = Vec::new();
    collect(tree, false, &mut out)?;
    Ok(out)
}

/// A `tag` predicate extracted from a search query, used by filtered-tag validation to prevent a
/// filtered tag from depending on another filtered tag (including via case, hierarchy, `~`, or
/// regex).
pub(crate) enum TagPredicate {
    /// `tag=value` (matches `value` or `value:*`, ASCII case-insensitively)
    Exact(String),
    /// `tag~value` (substring match ignoring case and accents)
    Contains(String),
    /// `tag~re:"pattern"` (regex match)
    Regex(String),
}

impl TagPredicate {
    /// Whether this predicate would match a tag named `tag_name`.
    pub(crate) fn matches_tag(&self, tag_name: &str) -> bool {
        match self {
            TagPredicate::Exact(target) => {
                tag_name.eq_ignore_ascii_case(target)
                    || (tag_name.len() > target.len()
                        && tag_name
                            .get(..target.len())
                            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(target))
                        && tag_name.as_bytes().get(target.len()) == Some(&b':'))
            }
            TagPredicate::Contains(needle) => compile_search_regex(&text_regex(needle, false))
                .is_ok_and(|re| re.is_match(tag_name)),
            TagPredicate::Regex(pattern) => {
                compile_search_regex(pattern).is_ok_and(|re| re.is_match(tag_name))
            }
        }
    }
}

/// Parses `query` and returns every `tag` predicate in it (including inside nested link queries).
pub(crate) fn extract_tag_predicates(query: &str) -> Result<Vec<TagPredicate>, crate::Error> {
    fn collect(tree: &TokenTree<'_>, out: &mut Vec<TagPredicate>) {
        match tree {
            TokenTree::Cons(op @ (Op::Equal | Op::Tilde), children) if children.len() == 2 => {
                let is_tag = matches!(
                    &children[0],
                    TokenTree::Atom(Atom::Field(f), _) if f.as_ref() == "tag"
                );
                if is_tag {
                    match (op, &children[1]) {
                        (Op::Equal, TokenTree::Atom(atom, _)) => {
                            if let Some((text, _)) = atom_as_text(atom) {
                                out.push(TagPredicate::Exact(text));
                            }
                        }
                        (Op::Tilde, TokenTree::Atom(Atom::Regex(r), _)) => {
                            out.push(TagPredicate::Regex(r.to_string()));
                        }
                        (Op::Tilde, TokenTree::Atom(atom, _)) => {
                            if let Some((text, _)) = atom_as_text(atom) {
                                out.push(TagPredicate::Contains(text));
                            }
                        }
                        _ => {}
                    }
                    return;
                }
                for child in children {
                    collect(child, out);
                }
            }
            TokenTree::Cons(_, children) => {
                for child in children {
                    collect(child, out);
                }
            }
            TokenTree::Atom(_, _) => {}
        }
    }
    let tree = Parser::new(query)
        .parse_expression()
        .map_err(search_error(query))?;
    let mut out = Vec::new();
    collect(&tree, &mut out);
    Ok(out)
}

impl Evaluate for Atom<'_> {
    fn evaluate(&self, context: &mut EvaluationContext) -> Result<(), Error> {
        match self {
            Atom::Field(field) => {
                context.field = Some(Field::from_str(field)?);
                context.params.push((*field).to_string());
                Ok(())
            }
            Atom::String(s) | Atom::Word(s) | Atom::DateLiteral(s) => {
                context.value_type = Some(FieldType::String);
                context.params.push(s.to_string());
                Ok(())
            }
            Atom::Integer(i) => {
                context.value_type = Some(FieldType::Integer);
                context.params.push(i.to_string());
                Ok(())
            }
            Atom::Float(f) => {
                context.value_type = Some(FieldType::Float);
                context.params.push(f.to_string());
                Ok(())
            }
            Atom::Boolean(b) => {
                context.value_type = Some(FieldType::Boolean);
                context.params.push(b.to_string());
                Ok(())
            }
            Atom::RelativeDate(d) => {
                context.value_type = Some(FieldType::DateTime);
                let sql = d.to_sql(context.zone()?);
                context.params.push(sql);
                Ok(())
            }
            Atom::Regex(r) => {
                context.value_type = Some(FieldType::Regex);
                context.params.push(r.to_string());
                Ok(())
            }
            Atom::Nil => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `expected` with each `text(x)` replaced by the SQL string of the regex that `~"x"` searches
    /// with, and each `text(word x)` by the one for `~x`, so expected queries stay readable.
    fn expand_text(expected: &str) -> String {
        let expected = expand_rank(expected);
        let mut out = String::new();
        let mut rest = expected.as_str();
        while let Some(start) = rest.find("text(") {
            let end = start + rest[start..].find(')').expect("`text(word ` is closed");
            out.push_str(&rest[..start]);
            let inner = &rest[start + "text(".len()..end];
            let (text, word_start) = match inner.strip_prefix("word ") {
                Some(word) => (word, true),
                None => (inner, false),
            };
            out.push_str(&sql_string(&sql_text_regex(text, word_start)));
            rest = &rest[end + 1..];
        }
        out.push_str(rest);
        out
    }

    /// `expected` with its `rank(q)` replaced by the `ORDER BY` term that ranks notes by the FTS5
    /// query `q`, and the `WITH` clause that term reads put before the query.
    fn expand_rank(expected: &str) -> String {
        let Some(start) = expected.find("rank(") else {
            return expected.to_string();
        };
        let end = start + expected[start..].find(')').expect("`rank(` is closed");
        let words = sql_string(&expected[start + "rank(".len()..end]);
        let select = expected.find("SELECT").expect("a query");
        format!(
            "{}{}{}{RELEVANCE_ORDER}{}",
            &expected[..select],
            relevance_cte(&words),
            &expected[select..start],
            &expected[end + 1..]
        )
    }

    #[test]
    fn explain_shows_the_tree_and_the_sql() {
        let explain = |query, output_type| Evaluator::new(query).explain(output_type).unwrap();
        assert_eq!(
            explain(
                r#"c.state=review "a (b" limit=2"#,
                EvaluatorReturnItemType::NoteIds
            ),
            expand_text(
                "Parsed:\n(and (and (= c.state review) (~  \"a (b\")) (= limit 2))\n\nSQL:\n\
                 SELECT DISTINCT n.id\nFROM note n\nLEFT JOIN card c ON n.id = c.note_id\n\
                 WHERE (c.state = 2 /* review */ AND n.data REGEXP text(a (b))\n\
                 ORDER BY rank(\"a b\"*), n.id ASC\nLIMIT 2\n"
            )
        );
        let cloze = explain("c.cloze~a or dog", EvaluatorReturnItemType::CardIds);
        assert!(
            cloze.contains("runs on its own") && cloze.matches("SELECT").count() == 2,
            "{cloze}"
        );
    }

    #[test]
    fn card_order_by_is_the_top_level_sort() {
        let order = |query| Evaluator::new(query).card_order_by().unwrap();
        assert_eq!(
            order("tag=a sort_by_desc=c.difficulty sort_by_asc=c.due"),
            [
                "((CASE WHEN c.state != 0 THEN c.difficulty END)) IS NULL ASC",
                "(CASE WHEN c.state != 0 THEN c.difficulty END) DESC",
                "c.due ASC",
            ]
        );
        assert_eq!(order("tag=a"), Vec::<String>::new());
        // A sort inside a limited branch only picks what the branch keeps
        assert_eq!(
            order("(tag=a sort_by_asc=c.due limit=5) or (tag=b limit=1)"),
            Vec::<String>::new()
        );
    }

    #[test]
    #[allow(clippy::too_many_lines, reason = "test data is long")]
    fn test_search_queries() {
        let inputs = vec![
            (
                "c.stability>=2.1",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id WHERE c.stability >= 2.1 ORDER BY n.id ASC",
            ),
            // Numbers are equal within a millionth.
            (
                "c.stability=2.1",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id WHERE c.stability BETWEEN 2.0999979 AND 2.1000021 ORDER BY n.id ASC",
            ),
            (
                "c.desired_retention!=0.9",
                "SELECT DISTINCT n.id FROM note n WHERE NOT EXISTS (SELECT 1 FROM (SELECT 1) LEFT JOIN card c ON c.note_id = n.id WHERE c.desired_retention BETWEEN 0.899999 AND 0.900001) ORDER BY n.id ASC",
            ),
            // Only data search - no joins needed
            (
                "dog",
                "SELECT DISTINCT n.id FROM note n WHERE n.data REGEXP text(word dog) ORDER BY rank(\"dog\"*), n.id ASC",
            ),
            // Card count
            (
                "c.count=2",
                "SELECT DISTINCT n.id FROM note n WHERE (SELECT COUNT(*) FROM card c2 WHERE c2.note_id = n.id) = 2 ORDER BY n.id ASC",
            ),
            (
                "dog c.count>=2",
                "SELECT DISTINCT n.id FROM note n WHERE (n.data REGEXP text(word dog) AND (SELECT COUNT(*) FROM card c2 WHERE c2.note_id = n.id) >= 2) ORDER BY rank(\"dog\"*), n.id ASC",
            ),
            // Tag search - checks note tags and correlated card tags without outer card join
            (
                "tag=math",
                "SELECT DISTINCT n.id FROM note n WHERE (EXISTS (SELECT 1 FROM note_tag nt JOIN tag t ON nt.tag_id = t.id WHERE nt.note_id = n.id AND (t.name LIKE 'math' OR t.name LIKE 'math:%')) OR EXISTS (SELECT 1 FROM card c2 JOIN card_tag ct ON ct.card_id = c2.id JOIN tag t ON ct.tag_id = t.id WHERE c2.note_id = n.id AND (t.name LIKE 'math' OR t.name LIKE 'math:%'))) ORDER BY n.id ASC",
            ),
            (
                r#"tag="math:measure-theory:homework""#,
                "SELECT DISTINCT n.id FROM note n WHERE (EXISTS (SELECT 1 FROM note_tag nt JOIN tag t ON nt.tag_id = t.id WHERE nt.note_id = n.id AND (t.name LIKE 'math:measure-theory:homework' OR t.name LIKE 'math:measure-theory:homework:%')) OR EXISTS (SELECT 1 FROM card c2 JOIN card_tag ct ON ct.card_id = c2.id JOIN tag t ON ct.tag_id = t.id WHERE c2.note_id = n.id AND (t.name LIKE 'math:measure-theory:homework' OR t.name LIKE 'math:measure-theory:homework:%'))) ORDER BY n.id ASC",
            ),
            // Exclude tag
            (
                "-tag=math",
                "SELECT DISTINCT n.id FROM note n WHERE NOT ((EXISTS (SELECT 1 FROM note_tag nt JOIN tag t ON nt.tag_id = t.id WHERE nt.note_id = n.id AND (t.name LIKE 'math' OR t.name LIKE 'math:%')) OR EXISTS (SELECT 1 FROM card c2 JOIN card_tag ct ON ct.card_id = c2.id JOIN tag t ON ct.tag_id = t.id WHERE c2.note_id = n.id AND (t.name LIKE 'math' OR t.name LIKE 'math:%')))) ORDER BY n.id ASC",
            ),
            // linked_to_note
            (
                "linked_to_note=gir",
                "SELECT DISTINCT n.id FROM note n WHERE EXISTS (SELECT 1 FROM note_link nl WHERE nl.parent_note_id = n.id AND nl.linked_note_id = 76967537148) ORDER BY n.id ASC",
            ),
            // Exclude linked_to_note
            (
                "-linked_to_note=gir",
                "SELECT DISTINCT n.id FROM note n WHERE NOT (EXISTS (SELECT 1 FROM note_link nl WHERE nl.parent_note_id = n.id AND nl.linked_note_id = 76967537148)) ORDER BY n.id ASC",
            ),
            // linked_to_keyword
            (
                r#"linked_to_keyword="foo""#,
                "SELECT DISTINCT n.id FROM note n WHERE EXISTS (SELECT 1 FROM note_link nl WHERE nl.parent_note_id = n.id AND nl.searched_keyword = 'foo') ORDER BY n.id ASC",
            ),
            // linked_from_note
            (
                "linked_from_note=a",
                "SELECT DISTINCT n.id FROM note n WHERE EXISTS (SELECT 1 FROM note_link nl WHERE nl.linked_note_id = n.id AND nl.parent_note_id = 10460353203) ORDER BY n.id ASC",
            ),
            // Note ids, in any case, compared in the order of their letters
            (
                "id=GIR",
                "SELECT DISTINCT n.id FROM note n WHERE n.id = 76967537148 ORDER BY n.id ASC",
            ),
            (
                "id>=gir and id<\"gja\"",
                "SELECT DISTINCT n.id FROM note n WHERE (n.id >= 76967537148 AND n.id < 77111026218) ORDER BY n.id ASC",
            ),
            // Convert types
            (
                "tag=2 or tag=true",
                "SELECT DISTINCT n.id FROM note n WHERE ((EXISTS (SELECT 1 FROM note_tag nt JOIN tag t ON nt.tag_id = t.id WHERE nt.note_id = n.id AND (t.name LIKE '2' OR t.name LIKE '2:%')) OR EXISTS (SELECT 1 FROM card c2 JOIN card_tag ct ON ct.card_id = c2.id JOIN tag t ON ct.tag_id = t.id WHERE c2.note_id = n.id AND (t.name LIKE '2' OR t.name LIKE '2:%'))) OR (EXISTS (SELECT 1 FROM note_tag nt JOIN tag t ON nt.tag_id = t.id WHERE nt.note_id = n.id AND (t.name LIKE 'true' OR t.name LIKE 'true:%')) OR EXISTS (SELECT 1 FROM card c2 JOIN card_tag ct ON ct.card_id = c2.id JOIN tag t ON ct.tag_id = t.id WHERE c2.note_id = n.id AND (t.name LIKE 'true' OR t.name LIKE 'true:%')))) ORDER BY n.id ASC",
            ),
            // Card search - negated card field uses NOT EXISTS on note searches
            (
                "-card.scheduler_buried=true",
                "SELECT DISTINCT n.id FROM note n WHERE NOT EXISTS (SELECT 1 FROM (SELECT 1) LEFT JOIN card c ON c.note_id = n.id WHERE c.special_state IS 3) ORDER BY n.id ASC",
            ),
            // Complex query - needs multiple joins
            (
                "dog and tag=math and -card.suspended=true",
                "SELECT DISTINCT n.id FROM note n WHERE ((n.data REGEXP text(word dog) AND (EXISTS (SELECT 1 FROM note_tag nt JOIN tag t ON nt.tag_id = t.id WHERE nt.note_id = n.id AND (t.name LIKE 'math' OR t.name LIKE 'math:%')) OR EXISTS (SELECT 1 FROM card c2 JOIN card_tag ct ON ct.card_id = c2.id JOIN tag t ON ct.tag_id = t.id WHERE c2.note_id = n.id AND (t.name LIKE 'math' OR t.name LIKE 'math:%')))) AND NOT EXISTS (SELECT 1 FROM (SELECT 1) LEFT JOIN card c ON c.note_id = n.id WHERE c.special_state IS 1)) ORDER BY rank(\"dog\"*), n.id ASC",
            ),
            (
                "dog and tag=math and card.suspended=false",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id WHERE ((n.data REGEXP text(word dog) AND (EXISTS (SELECT 1 FROM note_tag nt JOIN tag t ON nt.tag_id = t.id WHERE nt.note_id = n.id AND (t.name LIKE 'math' OR t.name LIKE 'math:%')) OR EXISTS (SELECT 1 FROM card c2 JOIN card_tag ct ON ct.card_id = c2.id JOIN tag t ON ct.tag_id = t.id WHERE c2.note_id = n.id AND (t.name LIKE 'math' OR t.name LIKE 'math:%')))) AND c.special_state IS NOT 1) ORDER BY rank(\"dog\"*), n.id ASC",
            ),
            // Custom data - no joins needed
            (
                "custom_data.x.y[1]>=123",
                "SELECT DISTINCT n.id FROM note n WHERE COALESCE(json_extract(n.custom_data, '$.x.y[1]') >= 123, 0) ORDER BY n.id ASC",
            ),
            // Custom data with string value containing special characters
            (
                r#"custom_data.card_key="preflop-hand|SB|K5o|default""#,
                "SELECT DISTINCT n.id FROM note n WHERE COALESCE(json_extract(n.custom_data, '$.card_key') = 'preflop-hand|SB|K5o|default', 0) ORDER BY n.id ASC",
            ),
            // A path on its own: the key is there and isn't `false` or `null`
            (
                "custom_data.flag -card.custom_data.a.b[0]",
                "SELECT DISTINCT n.id FROM note n WHERE (COALESCE(json_type(n.custom_data, '$.flag') NOT IN ('false', 'null'), 0) AND NOT EXISTS (SELECT 1 FROM (SELECT 1) LEFT JOIN card c ON c.note_id = n.id WHERE COALESCE(json_type(c.custom_data, '$.a.b[0]') NOT IN ('false', 'null'), 0))) ORDER BY n.id ASC",
            ),
            (
                "-custom_data.a.b=true c.custom_data.array[0].key>=1",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id WHERE (NOT (COALESCE(json_extract(n.custom_data, '$.a.b') = true, 0)) AND COALESCE(json_extract(c.custom_data, '$.array[0].key') >= 1, 0)) ORDER BY n.id ASC",
            ),
            // Regex search
            (
                "re:\"\\d{3}\"",
                "SELECT DISTINCT n.id FROM note n WHERE n.data REGEXP '\\d{3}' ORDER BY n.id ASC",
            ),
            (
                "data~re:\"\\d{3}\"",
                "SELECT DISTINCT n.id FROM note n WHERE n.data REGEXP '\\d{3}' ORDER BY n.id ASC",
            ),
            (
                "tag~re:\"^math\"",
                "SELECT DISTINCT n.id FROM note n WHERE (EXISTS (SELECT 1 FROM note_tag nt JOIN tag t ON nt.tag_id = t.id WHERE nt.note_id = n.id AND t.name REGEXP '^math') OR EXISTS (SELECT 1 FROM card c2 JOIN card_tag ct ON ct.card_id = c2.id JOIN tag t ON ct.tag_id = t.id WHERE c2.note_id = n.id AND t.name REGEXP '^math')) ORDER BY n.id ASC",
            ),
            // Negated groups
            (
                "-(dog or cat)",
                "SELECT DISTINCT n.id FROM note n WHERE NOT ((n.data REGEXP text(word dog) OR n.data REGEXP text(word cat))) ORDER BY n.id ASC",
            ),
            (
                "-(tag=math or dog)",
                "SELECT DISTINCT n.id FROM note n WHERE NOT (((EXISTS (SELECT 1 FROM note_tag nt JOIN tag t ON nt.tag_id = t.id WHERE nt.note_id = n.id AND (t.name LIKE 'math' OR t.name LIKE 'math:%')) OR EXISTS (SELECT 1 FROM card c2 JOIN card_tag ct ON ct.card_id = c2.id JOIN tag t ON ct.tag_id = t.id WHERE c2.note_id = n.id AND (t.name LIKE 'math' OR t.name LIKE 'math:%'))) OR n.data REGEXP text(word dog))) ORDER BY n.id ASC",
            ),
            (
                "-(tag=math and data~foo)",
                "SELECT DISTINCT n.id FROM note n WHERE NOT (((EXISTS (SELECT 1 FROM note_tag nt JOIN tag t ON nt.tag_id = t.id WHERE nt.note_id = n.id AND (t.name LIKE 'math' OR t.name LIKE 'math:%')) OR EXISTS (SELECT 1 FROM card c2 JOIN card_tag ct ON ct.card_id = c2.id JOIN tag t ON ct.tag_id = t.id WHERE c2.note_id = n.id AND (t.name LIKE 'math' OR t.name LIKE 'math:%'))) AND n.data REGEXP text(word foo))) ORDER BY n.id ASC",
            ),
            (
                "tag=math and -(data~re:\"20[0-9][0-9]-(fall|winter)-[0-9]+\" or data~re:\"fall[0-9][0-9]-sol[0-9]-[0-9]+\")",
                "SELECT DISTINCT n.id FROM note n WHERE ((EXISTS (SELECT 1 FROM note_tag nt JOIN tag t ON nt.tag_id = t.id WHERE nt.note_id = n.id AND (t.name LIKE 'math' OR t.name LIKE 'math:%')) OR EXISTS (SELECT 1 FROM card c2 JOIN card_tag ct ON ct.card_id = c2.id JOIN tag t ON ct.tag_id = t.id WHERE c2.note_id = n.id AND (t.name LIKE 'math' OR t.name LIKE 'math:%'))) AND NOT ((n.data REGEXP '20[0-9][0-9]-(fall|winter)-[0-9]+' OR n.data REGEXP 'fall[0-9][0-9]-sol[0-9]-[0-9]+'))) ORDER BY n.id ASC",
            ),
            // Values are quoted and LIKE wildcards are matched literally.
            (
                r#""don't" snake_case "100%" re:"it's""#,
                r#"SELECT DISTINCT n.id FROM note n WHERE (((n.data REGEXP text(don't) AND n.data REGEXP text(word snake_case)) AND n.data REGEXP text(100%)) AND n.data REGEXP 'it''s') ORDER BY rank("don t"* OR "snake case"* OR "100"*), n.id ASC"#,
            ),
            (
                "parser_name=name",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN parser p ON n.parser_id = p.id WHERE p.name = 'name' ORDER BY n.id ASC",
            ),
            (
                r#"custom_data["a's key"]>=1 tag="a_b""#,
                r#"SELECT DISTINCT n.id FROM note n WHERE (COALESCE(json_extract(n.custom_data, '$."a''s key"') >= 1, 0) AND (EXISTS (SELECT 1 FROM note_tag nt JOIN tag t ON nt.tag_id = t.id WHERE nt.note_id = n.id AND (t.name LIKE 'a\_b' ESCAPE '\' OR t.name LIKE 'a\_b:%' ESCAPE '\')) OR EXISTS (SELECT 1 FROM card c2 JOIN card_tag ct ON ct.card_id = c2.id JOIN tag t ON ct.tag_id = t.id WHERE c2.note_id = n.id AND (t.name LIKE 'a\_b' ESCAPE '\' OR t.name LIKE 'a\_b:%' ESCAPE '\')))) ORDER BY n.id ASC"#,
            ),
            // Words that start with a keyword, numbers and bare boolean fields
            (
                "orbit 2024 c.user_buried",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id WHERE ((n.data REGEXP text(word orbit) AND n.data REGEXP text(word 2024)) AND c.special_state IS 2) ORDER BY rank(\"orbit\"* OR \"2024\"*), n.id ASC",
            ),
            // Card states by name
            (
                "c.state=new or c.state!=Review",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id WHERE (c.state = 0 /* new */ OR NOT EXISTS (SELECT 1 FROM (SELECT 1) LEFT JOIN card c ON c.note_id = n.id WHERE c.state = 2 /* review */)) ORDER BY n.id ASC",
            ),
            // `!=` and `not` negate
            (
                "c.state!=0 not dog",
                "SELECT DISTINCT n.id FROM note n WHERE (NOT EXISTS (SELECT 1 FROM (SELECT 1) LEFT JOIN card c ON c.note_id = n.id WHERE c.state = 0 /* new */) AND NOT (n.data REGEXP text(word dog))) ORDER BY n.id ASC",
            ),
            // `and` binds tighter than `or`
            (
                "a or b c",
                "SELECT DISTINCT n.id FROM note n WHERE (n.data REGEXP text(word a) OR (n.data REGEXP text(word b) AND n.data REGEXP text(word c))) ORDER BY rank(\"a\"* OR \"b\"* OR \"c\"*), n.id ASC",
            ),
        ];
        for (input, expected_sql) in inputs {
            let evaluator = Evaluator::new(input);
            let query_str = evaluator
                .evaluate(EvaluatorReturnItemType::NoteIds)
                .unwrap();
            assert_eq!(
                query_str,
                expand_text(expected_sql),
                "Failed for input: {}",
                input
            );
        }
    }

    #[test]
    fn field_names_are_fields() {
        for field in FIELDS {
            assert!(Field::from_str(field.name).is_ok(), "{}", field.name);
        }
    }

    #[test]
    fn state_field_names_every_state() {
        let state = field_infos()
            .into_iter()
            .find(|f| f.name == "c.state")
            .unwrap();
        assert_eq!(
            state.values,
            ["new", "learning", "review", "relearning", "read"]
        );
        for name in state.values {
            assert!(state.about.contains(&name), "{name}");
        }
    }

    #[test]
    fn type_errors_say_how_to_write_the_value() {
        let error = |query| {
            render_error(
                query,
                &Evaluator::new(query)
                    .evaluate(EvaluatorReturnItemType::NoteIds)
                    .unwrap_err(),
            )
        };
        assert_eq!(
            error("c.due=tomorrow"),
            "`c.due` holds a date, so it can't be compared with text `tomorrow`\n\nhelp: Write a date, like `2026-10-17`, `today+1d` or `now-12h`, as in `c.due<=today`"
        );
        assert_eq!(
            error("card.suspended=yes"),
            "`card.suspended` holds `true` or `false`, so it can't be compared with text `yes`\n\nhelp: Write `true` or `false`, as in `card.suspended=false`"
        );
        assert_eq!(
            error("c.stability~2"),
            "`c.stability` holds a number, so it can't use `~`\n\nhelp: Use `=`, `<`, `<=`, `>` or `>=`, as in `c.stability>=30`"
        );
        for (query, op) in [("c.flag>red", ">"), ("c.flag<=2", "<=")] {
            assert!(
                error(query).starts_with(&format!("`c.flag` holds a flag, so it can't use `{op}`")),
                "{query}"
            );
        }
        assert_eq!(
            error("c.flag~pinkk"),
            "`c.flag` holds a flag, so it can't use `~`\n\nhelp: Use `=` or `!=`, as in `c.flag=red` or `c.flag!=none`"
        );
    }

    #[test]
    fn unknown_fields_suggest_similar_ones() {
        assert_eq!(similar_fields("tags"), ["tag"]);
        assert_eq!(similar_fields("due"), ["c.due"]);
        assert_eq!(similar_fields("sort_by"), ["sort_by_asc", "sort_by_desc"]);
        assert_eq!(similar_fields("c.stabilty"), ["c.stability"]);
        assert_eq!(similar_fields("Keywords"), ["keyword"]);
        assert_eq!(similar_fields("zebra"), Vec::<&str>::new());
        let error = Field::from_str("sort_by").unwrap_err().to_string();
        assert_eq!(
            error,
            "Unknown field `sort_by`: did you mean `sort_by_asc` or `sort_by_desc`?"
        );
    }

    #[test]
    fn test_search_query_errors() {
        let inputs = [
            // Missing value
            "tag=",
            // Invalid value
            "tag:personal",
            "-tag:personal",
            // Invalid field
            "tags=math",
            // Field type and value type do not match
            "card.scheduler_buried=test",
            // Field type and operator type do not match
            "data>2", // Strings do not have an order
            "id~2",   // Numbers cannot use containment operator
            // Note ids are letters, so numbers are rejected
            "id>100",
            "id=42",
            "linked_to_note=12",
            "linked_from_note=5",
            "id=gi-r",
            "id=abcdefghi",
            "c.suspended~2", // Booleans cannot use containment operator
            "c.suspended>2", // Booleans do not have an order
            // String as field is not allowed
            "\"test\"=2",
            // A custom data path after a colon
            "custom_data:\"$.x.y[1]\"=1",
            // Malformed custom data paths
            "custom_data.x.=1",
            "custom_data..x=1",
            "custom_data[x]=1",
            "custom_data[]",
            r#"custom_data["a\"b"]=1"#,
            "custom_data.x and",
            // Dangling operator
            "tag=math and",
            "or tag=math",
            // Unbalanced parentheses
            "(dog",
            "dog ) cat",
            "()",
            // Invalid regex usage
            "data=re:\"math\"",
            // Not a card state
            "c.state=suspended",
            // Not a time of reviews
            "c.rated[]=1",
            "c.rated[>=]=1",
            "c.rated[soon]=1",
            "c.rated[~x]=1",
            "c.rated[today",
            "c.rated[today]~1",
            "sort_by_asc=c.rated[today]",
            "c.retrievability~0.5",
            // Queries in parentheses only go with link fields, and only say which notes
            "tag=(math)",
            "linked_to_note~(tag=math)",
            "linked_to_note=()",
            "linked_to_note=(tag=math limit=1)",
            "linked_to_note=(tag=math sort_by_asc=id)",
            "linked_from_note=(c.cloze~x)",
            "linked_to_note=(tag=math",
        ];
        for input in inputs {
            let evaluator = Evaluator::new(input);
            let query_str_res = evaluator.evaluate(EvaluatorReturnItemType::NoteIds);
            assert!(
                query_str_res.is_err(),
                "Expected error for input: {}",
                input
            );
        }
    }

    #[test]
    #[allow(clippy::too_many_lines, reason = "test data is long")]
    fn test_relative_dates() {
        let gir = "(SELECT created_at FROM note WHERE id = 76967537148)";
        let today = "(SELECT CAST(strftime('%s', 'now', 'localtime', '-4 hours', 'start of day', '+4 hours', 'utc') AS INTEGER))";
        let inputs = [
            (
                "created_at<=note[gir].created_at",
                format!("SELECT DISTINCT n.id FROM note n WHERE n.created_at <= {gir} ORDER BY n.id ASC"),
            ),
            (
                "created_at<=note[gir].created_at and created_at>=note[gir].created_at-5d",
                format!(
                    "SELECT DISTINCT n.id FROM note n WHERE (n.created_at <= {gir} AND n.created_at >= (SELECT CAST(strftime('%s', {gir}, 'unixepoch', 'localtime', '-5 days', 'utc') AS INTEGER))) ORDER BY n.id ASC"
                ),
            ),
            (
                "updated_at>note[gir].updated_at",
                "SELECT DISTINCT n.id FROM note n WHERE n.updated_at > (SELECT updated_at FROM note WHERE id = 76967537148) ORDER BY n.id ASC".to_string(),
            ),
            (
                "c.due<=card[12].due",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id WHERE c.due <= (SELECT due FROM card WHERE id = 12) ORDER BY n.id ASC".to_string(),
            ),
            (
                "created_at>=today",
                format!("SELECT DISTINCT n.id FROM note n WHERE n.created_at >= {today} ORDER BY n.id ASC"),
            ),
            // A day stands for the whole day, so this is up to the end of the day 3 days from now.
            (
                "c.due<=today+3d",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id WHERE c.due < (SELECT CAST(strftime('%s', 'now', 'localtime', '-4 hours', 'start of day', '+4 hours', '+3 days', '+1 days', 'utc') AS INTEGER)) ORDER BY n.id ASC".to_string(),
            ),
            (
                "created_at=today",
                format!("SELECT DISTINCT n.id FROM note n WHERE n.created_at BETWEEN {today} AND ((SELECT CAST(strftime('%s', 'now', 'localtime', '-4 hours', 'start of day', '+4 hours', '+1 days', 'utc') AS INTEGER)) - 1) ORDER BY n.id ASC"),
            ),
            (
                "created_at>today-1w",
                "SELECT DISTINCT n.id FROM note n WHERE n.created_at >= (SELECT CAST(strftime('%s', 'now', 'localtime', '-4 hours', 'start of day', '+4 hours', '-7 days', '+1 days', 'utc') AS INTEGER)) ORDER BY n.id ASC".to_string(),
            ),
            // A fixed date is a local day too.
            (
                "created_at=2026-10-17",
                "SELECT DISTINCT n.id FROM note n WHERE n.created_at BETWEEN (SELECT CAST(strftime('%s', '2026-10-17', '+0 days', '+4 hours', 'utc') AS INTEGER)) AND ((SELECT CAST(strftime('%s', '2026-10-17', '+1 days', '+4 hours', 'utc') AS INTEGER)) - 1) ORDER BY n.id ASC".to_string(),
            ),
            (
                "created_at<2026-10-17 c.due<=2026-10-17",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id WHERE (n.created_at < (SELECT CAST(strftime('%s', '2026-10-17', '+0 days', '+4 hours', 'utc') AS INTEGER)) AND c.due < (SELECT CAST(strftime('%s', '2026-10-17', '+1 days', '+4 hours', 'utc') AS INTEGER))) ORDER BY n.id ASC".to_string(),
            ),
            // So are a month and a year.
            (
                "created_at=2026-10 c.due<2026",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id WHERE (n.created_at BETWEEN (SELECT CAST(strftime('%s', '2026-10-01', '+0 months', '+4 hours', 'utc') AS INTEGER)) AND ((SELECT CAST(strftime('%s', '2026-10-01', '+1 months', '+4 hours', 'utc') AS INTEGER)) - 1) AND c.due < (SELECT CAST(strftime('%s', '2026-01-01', '+0 months', '+4 hours', 'utc') AS INTEGER))) ORDER BY n.id ASC".to_string(),
            ),
            (
                "created_at>2026",
                "SELECT DISTINCT n.id FROM note n WHERE n.created_at >= (SELECT CAST(strftime('%s', '2026-01-01', '+12 months', '+4 hours', 'utc') AS INTEGER)) ORDER BY n.id ASC".to_string(),
            ),
            // A time without a zone is local.
            (
                "created_at>=2026-10-17T14:30 created_at<2026-10-17T14:30:05",
                "SELECT DISTINCT n.id FROM note n WHERE (n.created_at >= (SELECT CAST(strftime('%s', '2026-10-17 14:30:00', 'utc') AS INTEGER)) AND n.created_at < (SELECT CAST(strftime('%s', '2026-10-17 14:30:05', 'utc') AS INTEGER))) ORDER BY n.id ASC".to_string(),
            ),
            // Against text, they are text.
            (
                "keyword=2026-10 or keyword=2026",
                "SELECT DISTINCT n.id FROM note n WHERE (EXISTS (SELECT 1 FROM note_keyword nk WHERE nk.note_id = n.id AND nk.keyword = '2026-10') OR EXISTS (SELECT 1 FROM note_keyword nk WHERE nk.note_id = n.id AND nk.keyword = '2026')) ORDER BY n.id ASC".to_string(),
            ),
            // A time is exact.
            (
                "created_at>=2026-10-17T12:00:00Z",
                "SELECT DISTINCT n.id FROM note n WHERE n.created_at >= 1792238400 ORDER BY n.id ASC".to_string(),
            ),
            // Against text, a date is text (and ranked like a bare date word).
            (
                "data~2026-10-17",
                "SELECT DISTINCT n.id FROM note n WHERE n.data REGEXP text(word 2026-10-17) ORDER BY rank(\"2026 10 17\"*), n.id ASC".to_string(),
            ),
            (
                "-created_at>=now-12h",
                "SELECT DISTINCT n.id FROM note n WHERE NOT (n.created_at >= (SELECT CAST(strftime('%s', 'now', '-12 hours') AS INTEGER))) ORDER BY n.id ASC".to_string(),
            ),
            // `today` and `now` are still words when the field isn't a date.
            (
                "today",
                "SELECT DISTINCT n.id FROM note n WHERE n.data REGEXP text(word today) ORDER BY rank(\"today\"*), n.id ASC".to_string(),
            ),
            (
                "data~now",
                "SELECT DISTINCT n.id FROM note n WHERE n.data REGEXP text(word now) ORDER BY rank(\"now\"*), n.id ASC".to_string(),
            ),
            (
                "keyword=today-5d",
                "SELECT DISTINCT n.id FROM note n WHERE EXISTS (SELECT 1 FROM note_keyword nk WHERE nk.note_id = n.id AND nk.keyword = 'today-5d') ORDER BY n.id ASC".to_string(),
            ),
            // `note` followed by a group is not a reference.
            (
                "note(dog or cat)",
                "SELECT DISTINCT n.id FROM note n WHERE (n.data REGEXP text(word note) AND (n.data REGEXP text(word dog) OR n.data REGEXP text(word cat))) ORDER BY rank(\"note\"* OR \"dog\"* OR \"cat\"*), n.id ASC".to_string(),
            ),
        ];
        for (input, expected_sql) in inputs {
            let query_str = Evaluator::new(input)
                .evaluate(EvaluatorReturnItemType::NoteIds)
                .unwrap();
            assert_eq!(
                query_str,
                expand_text(&expected_sql),
                "Failed for input: {}",
                input
            );
        }
    }

    #[test]
    fn test_relative_date_errors() {
        let inputs = [
            // Not a date field
            "c.stability>=note[gir].created_at",
            "id=note[gir].created_at",
            // A date can't be searched for as text
            "created_at~note[gir].created_at",
            "created_at~today",
            "created_at~2026-10-17",
            "created_at~2026-10",
            "created_at=2026-13",
            "created_at=12345",
            "created_at=2026-10-17T25:00",
            "created_at=2026-10-17T14",
            // Malformed references and offsets
            "created_at>=note[gir",
            "created_at>=note[gir].due",
            "created_at>=note[12].created_at",
            "created_at>=card[gir].due",
            "created_at>=today-5",
            "created_at>=today-5x",
            "created_at>=nowish",
        ];
        for input in inputs {
            let query_str_res = Evaluator::new(input).evaluate(EvaluatorReturnItemType::NoteIds);
            assert!(
                query_str_res.is_err(),
                "Expected error for input: {}",
                input
            );
        }
    }

    #[sqlx::test]
    async fn relative_dates_select_by_another_notes_timestamp(pool: SqlitePool) {
        let now = chrono::Utc::now().timestamp();
        let day = 24 * 60 * 60;
        sqlx::query("INSERT INTO parser (id, name, usn) VALUES (1, 'markdown', -1)")
            .execute(&pool)
            .await
            .unwrap();
        // `d` is the reference note. `b` and `c` were created in the 5 days before it, `a` before
        // that and `e` after it.
        let notes = [
            ("a", now - 20 * day),
            ("b", now - 14 * day),
            ("c", now - 10 * day - 60),
            ("d", now - 10 * day),
            ("e", now - 60),
        ];
        for (letters, created_at) in notes {
            sqlx::query(
                "INSERT INTO note (id, data, created_at, updated_at, custom_data, parser_id, usn) VALUES (?, '', ?, ?, '{}', 1, -1)",
            )
            .bind(letters.parse::<NoteId>().unwrap())
            .bind(created_at)
            .bind(created_at)
            .execute(&pool)
            .await
            .unwrap();
        }
        let search = async |query: &str| {
            let mut ids = Evaluator::new(query)
                .get_note_ids(&pool)
                .await?
                .into_iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>();
            ids.sort();
            Ok::<_, crate::Error>(ids)
        };

        assert_eq!(
            search("created_at<=note[d].created_at and created_at>=note[d].created_at-5d")
                .await
                .unwrap(),
            ["b", "c", "d"]
        );
        assert_eq!(
            search("created_at>note[d].created_at").await.unwrap(),
            ["e"]
        );
        // `e` was created a minute ago, so it is after the start of yesterday at any time of day.
        assert_eq!(search("created_at>=today-1d").await.unwrap(), ["e"]);
        assert_eq!(search("created_at<now-15d").await.unwrap(), ["a"]);

        let error = search("created_at<=note[z].created_at").await.unwrap_err();
        assert!(
            error.to_string().contains("note `z`, which doesn't exist"),
            "{error}"
        );
    }

    #[sqlx::test]
    async fn searches_text_tags_and_days(
        pool_options: sqlx::sqlite::SqlitePoolOptions,
        options: sqlx::sqlite::SqliteConnectOptions,
    ) {
        // Text searches need `REGEXP`.
        let pool = crate::helpers::pool_with_regexp(pool_options, options).await;
        let exec = async |sql: &str| {
            sqlx::query(AssertSqlSafe(sql))
                .execute(&pool)
                .await
                .unwrap();
        };
        exec("INSERT INTO parser (id, name, usn) VALUES (1, 'markdown', -1)").await;
        // Days start at 4 AM, so before then, yesterday is the day before the calendar's.
        let zone = crate::api::queue::tests::zone();
        let today = crate::helpers::study_date(chrono::Utc::now(), zone);
        let yesterday = today - chrono::Days::new(1);
        let (start_of_yesterday, end_of_yesterday) = crate::helpers::get_start_end_local_date(
            &(crate::helpers::get_start_end_local_date(&chrono::Utc::now(), zone).0
                - chrono::Duration::seconds(1)),
            zone,
        );
        let (start_of_yesterday, end_of_yesterday) =
            (start_of_yesterday.timestamp(), end_of_yesterday.timestamp());
        // `a` to `c` have cards, `d` has none. `b` was created at the start of yesterday, `c` at
        // the end of it, and the others today.
        let now = chrono::Utc::now().timestamp();
        let notes = [
            ("a", "don't use snake_case", now),
            ("b", "dont use snakeXcase", start_of_yesterday),
            ("c", "100% orbit", end_of_yesterday),
            ("d", "1000 or bit", now),
        ];
        for (letters, data, created_at) in notes {
            sqlx::query(
                "INSERT INTO note (id, data, created_at, updated_at, custom_data, parser_id, usn) VALUES (?, ?, ?, ?, '{}', 1, -1)",
            )
            .bind(letters.parse::<NoteId>().unwrap())
            .bind(data)
            .bind(created_at)
            .bind(created_at)
            .execute(&pool)
            .await
            .unwrap();
        }
        for letters in ["a", "b", "c"] {
            sqlx::query(
                r#"INSERT INTO card (note_id, "order", back_type, due, stability, difficulty,
                   desired_retention, state, custom_data, created_at, updated_at, usn, stability_fast) VALUES (?, 1, 1, 0, 0, 0, 0.9, 0, '{}', strftime('%s', 'now'), strftime('%s', 'now'), -1, 0)"#,
            )
            .bind(letters.parse::<NoteId>().unwrap())
            .execute(&pool)
            .await
            .unwrap();
        }
        exec("INSERT INTO tag (id, name, description, auto_delete, created_at, updated_at, usn, reschedule) VALUES (1, 'math', '', 0, strftime('%s', 'now'), strftime('%s', 'now'), -1, 1), (2, 'math:algebra', '', 0, strftime('%s', 'now'), strftime('%s', 'now'), -1, 1), (3, 'physics:math', '', 0, strftime('%s', 'now'), strftime('%s', 'now'), -1, 1), (4, 'mathx', '', 0, strftime('%s', 'now'), strftime('%s', 'now'), -1, 1)").await;
        // `a` is tagged `math`, `b` a descendant, `c` has `math` in the middle and `d` (with no
        // cards) is `mathx`.
        exec(&format!(
            "INSERT INTO note_tag (note_id, tag_id) VALUES ({}, 1), ({}, 2), ({}, 3), ({}, 4)",
            "a".parse::<NoteId>().unwrap().packed(),
            "b".parse::<NoteId>().unwrap().packed(),
            "c".parse::<NoteId>().unwrap().packed(),
            "d".parse::<NoteId>().unwrap().packed(),
        ))
        .await;

        let search = async |query: &str| {
            let mut ids = Evaluator::new(query)
                .get_note_ids(&pool)
                .await
                .unwrap()
                .into_iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>();
            ids.sort();
            ids
        };
        assert_eq!(search("\"don't\"").await, ["a"]);
        assert_eq!(search("snake_case").await, ["a"]);
        assert_eq!(search("\"100%\"").await, ["c"]);
        assert_eq!(search("orbit").await, ["c"]);
        assert_eq!(search("1000").await, ["d"]);
        // A word finds words that start with it, and quoted text finds it anywhere.
        assert_eq!(search("bit").await, ["d"]);
        assert_eq!(search("\"bit\"").await, ["c", "d"]);
        assert_eq!(search("snake").await, ["a", "b"]);
        assert_eq!(search("case").await, Vec::<String>::new());
        assert_eq!(search("data~\"case\"").await, ["a", "b"]);
        // Case and accents are ignored, in the query and in the note.
        exec(&format!(
            "UPDATE note SET data = 'Ça Fait Été, ﬁn' WHERE id = {}",
            "d".parse::<NoteId>().unwrap().packed()
        ))
        .await;
        assert_eq!(search("\"CA FAIT\"").await, ["d"]);
        assert_eq!(search("\"fait ete\"").await, ["d"]);
        assert_eq!(search("ÉTÉ").await, ["d"]);
        exec(&format!(
            "UPDATE note SET data = 'cafe\u{301} Straße ΣΊΣΥΦΟΣ' WHERE id = {}",
            "d".parse::<NoteId>().unwrap().packed()
        ))
        .await;
        assert_eq!(search("café").await, ["d"]);
        assert_eq!(search("straße σίσυφος").await, ["d"]);
        assert_eq!(search("tag=math").await, ["a", "b"]);
        assert_eq!(search("tag=mathx").await, ["d"]);
        assert_eq!(search("-tag=math").await, ["c", "d"]);
        assert_eq!(search("created_at=today-1d").await, ["b", "c"]);
        assert_eq!(search(&format!("created_at={yesterday}")).await, ["b", "c"]);
        assert_eq!(search(&format!("created_at>{yesterday}")).await, ["a", "d"]);
        assert_eq!(search("created_at<today").await, ["b", "c"]);
        // `0.9` as an `f32` is still `0.9`.
        exec(&format!(
            "UPDATE card SET desired_retention = {} WHERE note_id = {}",
            f64::from(0.9_f32),
            "a".parse::<NoteId>().unwrap().packed()
        ))
        .await;
        assert_eq!(search("c.desired_retention=0.9").await, ["a", "b", "c"]);
        // `a` and `d` were created this month and year, and `b` and `c` too unless yesterday was in
        // the last one.
        let this_month = search(&format!("created_at={}", today.format("%Y-%m"))).await;
        assert!(
            this_month.starts_with(&["a".to_string()]) && this_month.contains(&"d".to_string())
        );
        let this_year = search(&format!("created_at>={}", today.format("%Y"))).await;
        assert!(this_year.contains(&"a".to_string()) && this_year.contains(&"d".to_string()));
        assert_eq!(
            search(&format!("created_at>{}", today.format("%Y"))).await,
            Vec::<String>::new()
        );
    }

    #[sqlx::test]
    #[allow(clippy::too_many_lines, reason = "test data is long")]
    async fn searches_review_history(pool: SqlitePool) {
        let exec = async |sql: &str| {
            sqlx::query(AssertSqlSafe(sql))
                .execute(&pool)
                .await
                .unwrap();
        };
        let now = chrono::Utc::now().timestamp();
        let day = 24 * 60 * 60;
        exec("INSERT INTO parser (id, name, usn) VALUES (1, 'markdown', -1)").await;
        // `a` was reviewed 20, 10 and 2 days ago, lapsing 10 days ago, and is due in 5 days. `b`
        // was reviewed 30 days ago and crammed yesterday. `c` is new.
        let cards = [
            ("a", 1, 2, 10.0, now + 5 * day),
            ("b", 2, 2, 1.0, now + day),
            ("c", 3, 0, 0.0, now),
        ];
        for (letters, card_id, state, stability, due) in cards {
            let note_id = letters.parse::<NoteId>().unwrap();
            sqlx::query(
                "INSERT INTO note (id, data, created_at, updated_at, custom_data, parser_id, usn) VALUES (?, '', 0, 0, '{}', 1, -1)",
            )
            .bind(note_id)
            .execute(&pool)
            .await
            .unwrap();
            sqlx::query(
                r#"INSERT INTO card (id, note_id, "order", back_type, created_at, updated_at, due,
                   stability, stability_fast, difficulty, desired_retention, state, custom_data,
                   usn)
                   VALUES (?1, ?2, 1, 1, 0, 0, ?3, ?4, ?4, 5, 0.9, ?5, '{}', -1)"#,
            )
            .bind(card_id)
            .bind(note_id)
            .bind(due)
            .bind(stability)
            .bind(state)
            .execute(&pool)
            .await
            .unwrap();
        }
        // (card, days ago, kind, rating, previous state)
        let reviews = [
            (1, 20, 0, 3, 0),
            (1, 10, 0, 1, 2),
            (1, 2, 0, 3, 3),
            (2, 30, 0, 4, 0),
            (2, 1, 16, 1, 2),
        ];
        for (card_id, days_ago, kind, rating, previous_state) in reviews {
            sqlx::query(
                "INSERT INTO review_log (card_id, reviewed_at, kind, rating, scheduler_name, previous_state, custom_data, usn) VALUES (?, ?, ?, ?, 'fsrs', ?, '{}', -1)",
            )
            .bind(card_id)
            .bind(now - days_ago * day)
            .bind(kind)
            .bind(rating)
            .bind(previous_state)
            .execute(&pool)
            .await
            .unwrap();
        }
        let search = async |query: &str| {
            Evaluator::new(query)
                .get_card_ids(&pool)
                .await
                .unwrap_or_else(|e| panic!("{query}: {e}"))
        };
        assert_eq!(search("c.reviewed>=today-7d").await, [1]);
        assert_eq!(search("-c.reviewed>=today-7d").await, [3, 2]);
        assert_eq!(search("c.rated[>=today-7d]").await, [1]);
        assert_eq!(search("c.rated[>=today-15d]=1").await, [1]);
        assert_eq!(search("c.rated[>=today-5d]=1").await, Vec::<CardId>::new());
        // The cram is not a rating.
        assert_eq!(search("c.rated=1").await, [1]);
        assert_eq!(search("card.rated[<today-25d]=4").await, [2]);
        assert_eq!(search("c.rated[today-2d]").await, [1]);
        assert_eq!(search("c.reps>=2").await, [1]);
        assert_eq!(search("c.reps=0").await, [3]);
        assert_eq!(search("c.lapses=1").await, [1]);
        assert_eq!(search("c.interval=7").await, [1]);
        assert_eq!(
            search("c.interval>=1 c.interval<2").await,
            Vec::<CardId>::new()
        );
        assert_eq!(search("c.retrievability<0.8").await, [2]);
        assert_eq!(search("-c.retrievability<0.8").await, [3, 1]);
        assert_eq!(search("c.retrievability>0").await, [2, 1]);
        assert_eq!(search("c.retrievability>1").await, Vec::<CardId>::new());
        // The same retrievability as FSRS gives
        let config = read_external_config().unwrap();
        let curve = crate::schedulers::fsrs::utils::Curve::new(&config);
        let memory = crate::schedulers::CardMemory {
            stability: 10.0,
            stability_fast: 10.0,
            difficulty: 5.0,
        };
        let recall = curve.retrievability(memory, 2.0);
        assert_eq!(
            search(&format!(
                "c.retrievability>{} c.retrievability<{}",
                recall - 0.001,
                recall + 0.001
            ))
            .await,
            [1]
        );
        // At a later time, as FSRS would predict it then: 28 days on is 30 days after the review
        let later = curve.retrievability(memory, 30.0);
        assert!(later < recall - 0.05);
        assert_eq!(
            search(&format!(
                "c.retrievability[now+28d]>{} c.retrievability[now+28d]<{}",
                later - 0.001,
                later + 0.001
            ))
            .await,
            [1]
        );
        // A day stands for its start, and a time before the last review for the review itself.
        assert_eq!(search("c.retrievability[today+400d]<0.8").await, [2, 1]);
        assert_eq!(search("c.retrievability[2000-01-01]>0.999").await, [2, 1]);
        for bad in [
            "c.retrievability[soon]<0.5",
            "c.retrievability[>=today]<0.5",
            "c.retrievability[]<0.5",
        ] {
            assert!(
                Evaluator::new(bad).get_card_ids(&pool).await.is_err(),
                "{bad} should be an error"
            );
        }
        // Cards with no retrievability come last.
        assert_eq!(search("sort_by_asc=c.retrievability").await, [2, 1, 3]);
        assert_eq!(search("sort_by_desc=c.retrievability").await, [1, 2, 3]);
        assert_eq!(search("sort_by_desc=c.lapses,c.id").await, [1, 3, 2]);
        // A read-only card's Seen is a rating, but not an Again, though both are 1.
        sqlx::query(
            "INSERT INTO review_log (card_id, reviewed_at, kind, rating, scheduler_name, previous_state, custom_data, usn) VALUES (3, ?, 0, 1, 'read', 0, '{}', -1)",
        )
        .bind(now - day)
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(search("c.rated[>=today-7d]").await, [3, 1]);
        assert_eq!(search("c.rated=1").await, [1]);
    }

    #[sqlx::test]
    async fn searches_leeches_by_card(pool: SqlitePool) {
        let threshold = read_external_config().unwrap().leech.lapses_threshold;
        sqlx::query("INSERT INTO parser (id, name, usn) VALUES (1, 'markdown', -1)")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO note (id, data, created_at, updated_at, custom_data, parser_id, usn) VALUES (1, '', 0, 0, '{}', 1, -1)",
        )
        .execute(&pool)
        .await
        .unwrap();
        // Of the note's 3 cards, 2 lapsed `threshold` times, and the suspended 3 one time fewer.
        let cards = [
            (1, 0, None),
            (2, threshold, None),
            (3, threshold - 1, Some(1)),
        ];
        for (card_id, lapses, special_state) in cards {
            sqlx::query(
                r#"INSERT INTO card (id, note_id, "order", back_type, due, stability, difficulty,
                   desired_retention, state, special_state, custom_data, created_at, updated_at, usn, stability_fast) VALUES (?, 1, ?, 1, 0, 1, 5, 0.9, 3, ?, '{}', strftime('%s', 'now'), strftime('%s', 'now'), -1, 1)"#,
            )
            .bind(card_id)
            .bind(card_id)
            .bind(special_state)
            .execute(&pool)
            .await
            .unwrap();
            for i in 0..lapses {
                sqlx::query(
                    "INSERT INTO review_log (card_id, reviewed_at, kind, rating, scheduler_name, previous_state, custom_data, usn) VALUES (?, ?, 0, 1, 'fsrs', 2, '{}', -1)",
                )
                .bind(card_id)
                .bind(i64::from(i))
                .execute(&pool)
                .await
                .unwrap();
            }
        }
        let search = async |query: &str| {
            let mut ids = Evaluator::new(query)
                .get_card_ids(&pool)
                .await
                .unwrap_or_else(|e| panic!("{query}: {e}"));
            ids.sort_unstable();
            ids
        };
        assert_eq!(search("c.leech").await, [2]);
        assert_eq!(search("c.leech=true -c.suspended").await, [2]);
        assert_eq!(search("-c.leech").await, [1, 3]);
        assert_eq!(search("c.leech=false").await, [1, 3]);
        assert_eq!(search("c.leech or c.suspended").await, [2, 3]);
        assert_eq!(
            search(&format!("c.lapses>={threshold}")).await,
            search("c.leech").await
        );
    }

    #[sqlx::test]
    async fn searches_postponed_cards(pool: SqlitePool) {
        let now = chrono::Utc::now().timestamp();
        let day = 24 * 60 * 60;
        sqlx::query("INSERT INTO parser (id, name, usn) VALUES (1, 'markdown', -1)")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO note (id, data, created_at, updated_at, custom_data, parser_id, usn) VALUES (1, '', 0, 0, '{}', 1, -1)",
        )
        .execute(&pool)
        .await
        .unwrap();
        for card_id in 1..=4 {
            sqlx::query(
                r#"INSERT INTO card (id, note_id, "order", back_type, due, stability, difficulty,
                   desired_retention, state, custom_data, created_at, updated_at, usn, stability_fast) VALUES (?, 1, ?, 1, 0, 1, 5, 0.9, 2, '{}', strftime('%s', 'now'), strftime('%s', 'now'), -1, 1)"#,
            )
            .bind(card_id)
            .bind(card_id)
            .execute(&pool)
            .await
            .unwrap();
        }
        // 1 was postponed today, 2 ten days ago, and 3 advanced today. 4 was only reviewed.
        let moves = [(1, 0, 5), (2, 10, 3), (3, 0, -2)];
        for (card_id, days_ago, days_moved) in moves {
            let moved_at = now - days_ago * day;
            let data = crate::model::RescheduleData {
                previous_due: chrono::DateTime::from_timestamp(moved_at, 0).unwrap(),
                due: chrono::DateTime::from_timestamp(moved_at + days_moved * day, 0).unwrap(),
                origin: if days_moved > 0 {
                    crate::model::RescheduleOrigin::Postpone
                } else {
                    crate::model::RescheduleOrigin::Advance
                },
            };
            sqlx::query(
                "INSERT INTO review_log (card_id, reviewed_at, kind, scheduler_name, previous_state, custom_data, usn) VALUES (?, ?, ?, 'fsrs', 2, ?, -1)",
            )
            .bind(card_id)
            .bind(moved_at)
            .bind(ReviewLogKind::Reschedule)
            .bind(serde_json::to_value(data).unwrap())
            .execute(&pool)
            .await
            .unwrap();
        }
        sqlx::query(
            "INSERT INTO review_log (card_id, reviewed_at, kind, rating, scheduler_name, previous_state, custom_data, usn) VALUES (4, ?, 0, 3, 'fsrs', 2, '{}', -1)",
        )
        .bind(now)
        .execute(&pool)
        .await
        .unwrap();
        let search = async |query: &str| {
            let mut ids = Evaluator::new(query)
                .get_card_ids(&pool)
                .await
                .unwrap_or_else(|e| panic!("{query}: {e}"));
            ids.sort_unstable();
            ids
        };
        assert_eq!(search("c.postponed").await, [1, 2]);
        assert_eq!(search("c.postponed[today]").await, [1]);
        assert_eq!(search("card.postponed[>=today-14d]").await, [1, 2]);
        assert_eq!(search("c.postponed[<today]").await, [2]);
        assert_eq!(search("-c.postponed[today]").await, [2, 3, 4]);
        assert_eq!(search("c.postponed[today]=false").await, [2, 3, 4]);
        assert_eq!(search("c.postponed=false").await, [3, 4]);
        // A move is not a review.
        assert_eq!(search("c.rated[today]").await, [4]);
        assert_eq!(search("c.reps=0").await, [1, 2, 3]);
        assert!(
            Evaluator::new("c.postponed[soon]")
                .get_card_ids(&pool)
                .await
                .is_err()
        );
    }

    #[sqlx::test]
    async fn negated_special_states_match_cards_without_one(pool: SqlitePool) {
        sqlx::query("INSERT INTO parser (id, name, usn) VALUES (1, 'markdown', -1)")
            .execute(&pool)
            .await
            .unwrap();
        // `a` has a card with no special state and a buried one, `b` only one with none, and `c`
        // a suspended one.
        let cards = [
            ("a", 1, None),
            ("a", 2, Some(crate::model::SpecialState::UserBuried)),
            ("b", 3, None),
            ("c", 4, Some(crate::model::SpecialState::Suspended)),
        ];
        for (letters, card_id, special_state) in cards {
            let note_id = letters.parse::<NoteId>().unwrap();
            sqlx::query(
                "INSERT OR IGNORE INTO note (id, data, created_at, updated_at, custom_data, parser_id, usn) VALUES (?, '', 0, 0, '{}', 1, -1)",
            )
            .bind(note_id)
            .execute(&pool)
            .await
            .unwrap();
            sqlx::query(
                r#"INSERT INTO card (id, note_id, "order", back_type, due, stability, difficulty,
                   desired_retention, state, special_state, custom_data, created_at, updated_at, usn, stability_fast) VALUES (?, ?, ?, 1, 0, 0, 5, 0.9, 0, ?, '{}', strftime('%s', 'now'), strftime('%s', 'now'), -1, 0)"#,
            )
            .bind(card_id)
            .bind(note_id)
            .bind(card_id)
            .bind(special_state)
            .execute(&pool)
            .await
            .unwrap();
        }
        let cards = async |query: &str| {
            let mut ids = Evaluator::new(query)
                .get_card_ids(&pool)
                .await
                .unwrap_or_else(|e| panic!("{query}: {e}"));
            ids.sort_unstable();
            ids
        };
        assert_eq!(cards("c.user_buried").await, [2]);
        assert_eq!(cards("-c.user_buried").await, [1, 3, 4]);
        assert_eq!(cards("c.user_buried=false").await, [1, 3, 4]);
        assert_eq!(cards("-c.suspended").await, [1, 2, 3]);
        assert_eq!(cards("c.suspended!=true").await, [1, 2, 3]);
        assert_eq!(cards("-c.scheduler_buried").await, [1, 2, 3, 4]);
        assert_eq!(cards("-(c.user_buried or c.suspended)").await, [1, 3]);
        let notes = async |query: &str| {
            Evaluator::new(query)
                .get_note_ids(&pool)
                .await
                .unwrap_or_else(|e| panic!("{query}: {e}"))
        };
        let ids = |letters: &[&str]| {
            letters
                .iter()
                .map(|l| l.parse::<NoteId>().unwrap())
                .collect::<Vec<_>>()
        };
        // `-c.user_buried` on notes is the exact complement of `c.user_buried`, while
        // `c.user_buried=false` finds notes having a non-buried card.
        assert_eq!(notes("c.user_buried").await, ids(&["a"]));
        assert_eq!(notes("-c.user_buried").await, ids(&["b", "c"]));
        assert_eq!(notes("c.user_buried=false").await, ids(&["a", "b", "c"]));
        assert_eq!(notes("-c.suspended").await, ids(&["a", "b"]));
    }

    #[sqlx::test]
    async fn searches_notes_linked_to_a_query(pool: SqlitePool) {
        let exec = async |sql: &str| {
            sqlx::query(AssertSqlSafe(sql))
                .execute(&pool)
                .await
                .unwrap();
        };
        let id = |letters: &str| letters.parse::<NoteId>().unwrap().packed();
        exec("INSERT INTO parser (id, name, usn) VALUES (1, 'markdown', -1)").await;
        exec("INSERT INTO tag (id, name, description, auto_delete, created_at, updated_at, usn, reschedule) VALUES (1, 'math', '', 0, strftime('%s', 'now'), strftime('%s', 'now'), -1, 1)")
            .await;
        // `a` links to `m`, which is tagged `math`, `b` links to `a`, `c` links to `x`, which isn't,
        // and `d` links to nothing.
        for letters in ["a", "b", "c", "d", "m", "x"] {
            exec(&format!(
                "INSERT INTO note (id, data, created_at, updated_at, custom_data, parser_id, usn) VALUES ({}, '', 0, 0, '{{}}', 1, -1)",
                id(letters)
            ))
            .await;
        }
        exec(&format!(
            "INSERT INTO note_tag (note_id, tag_id) VALUES ({}, 1)",
            id("m")
        ))
        .await;
        for (order, (from, to)) in [("a", "m"), ("b", "a"), ("c", "x")].into_iter().enumerate() {
            exec(&format!(
                "INSERT INTO note_link (parent_note_id, linked_note_id, \"order\", searched_keyword, relation) VALUES ({}, {}, {order}, 'k', 0)",
                id(from),
                id(to)
            ))
            .await;
        }
        let search = async |query: &str| {
            Evaluator::new(query)
                .get_note_ids(&pool)
                .await
                .unwrap_or_else(|e| panic!("{query}: {e}"))
                .into_iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(search("linked_to_note=(tag=math)").await, ["a"]);
        assert_eq!(
            search("linked_from_note=(tag=math)").await,
            Vec::<String>::new()
        );
        assert_eq!(search("linked_from_note=(linked_to_note=m)").await, ["m"]);
        assert_eq!(
            search("-linked_to_note=(tag=math)").await,
            ["b", "c", "d", "m", "x"]
        );
        assert_eq!(
            search("linked_to_note!=(tag=math)").await,
            search("-linked_to_note=(tag=math)").await
        );
        assert_eq!(
            search("linked_to_note=(linked_to_note=(tag=math))").await,
            ["b"]
        );
        assert_eq!(search("linked_to_note=(-tag=math)").await, ["b", "c"]);
        // Still a single note without parentheses
        assert_eq!(search("linked_to_note=x").await, ["c"]);
    }

    #[sqlx::test]
    async fn searches_notes_along_chains_of_links(pool: SqlitePool) {
        let exec = async |sql: &str| {
            sqlx::query(AssertSqlSafe(sql))
                .execute(&pool)
                .await
                .unwrap();
        };
        let id = |letters: &str| letters.parse::<NoteId>().unwrap().packed();
        exec("INSERT INTO parser (id, name, usn) VALUES (1, 'markdown', -1)").await;
        exec("INSERT INTO tag (id, name, description, auto_delete, created_at, updated_at, usn, reschedule) VALUES (1, 'top', '', 0, strftime('%s', 'now'), strftime('%s', 'now'), -1, 1)").await;
        exec("INSERT INTO tag (id, name, description, auto_delete, created_at, updated_at, usn, reschedule) VALUES (2, 'fa', '', 0, strftime('%s', 'now'), strftime('%s', 'now'), -1, 1)").await;
        // `s` (tagged `top`) -> `a` (fa) -> `b` (fa) -> `c` (fa) -> `a`, a cycle, and
        // `s` -> `m` (untagged) -> `d` (fa). `x` links to `s`. `u` is unlinked.
        for letters in ["s", "a", "b", "c", "m", "d", "x", "u"] {
            exec(&format!(
                "INSERT INTO note (id, data, created_at, updated_at, custom_data, parser_id, usn) VALUES ({}, '', 0, 0, '{{}}', 1, -1)",
                id(letters)
            ))
            .await;
        }
        for (note, tag) in [("s", 1), ("a", 2), ("b", 2), ("c", 2), ("d", 2)] {
            exec(&format!(
                "INSERT INTO note_tag (note_id, tag_id) VALUES ({}, {tag})",
                id(note)
            ))
            .await;
        }
        let links = [
            ("s", "a"),
            ("a", "b"),
            ("b", "c"),
            ("c", "a"),
            ("s", "m"),
            ("m", "d"),
            ("x", "s"),
        ];
        for (order, (from, to)) in links.into_iter().enumerate() {
            exec(&format!(
                "INSERT INTO note_link (parent_note_id, linked_note_id, \"order\", searched_keyword, relation) VALUES ({}, {}, {order}, 'k', 0)",
                id(from),
                id(to)
            ))
            .await;
        }
        // A link that matched no note is not followed.
        exec(&format!(
            "INSERT INTO note_link (parent_note_id, linked_note_id, \"order\", searched_keyword, relation) VALUES ({}, NULL, 9, 'missing', 0)",
            id("d")
        ))
        .await;
        let search = async |query: &str| {
            let mut ids = Evaluator::new(query)
                .get_note_ids(&pool)
                .await
                .unwrap_or_else(|e| panic!("{query}: {e}"))
                .into_iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>();
            ids.sort();
            ids
        };
        assert_eq!(
            search("prerequisite_of=(tag=top)").await,
            ["a", "b", "c", "d", "m"]
        );
        assert_eq!(
            search("prerequisite_of=(tag=top depth<=1)").await,
            ["a", "m"]
        );
        assert_eq!(
            search("prerequisite_of=(tag=top depth<3)").await,
            ["a", "b", "d", "m"]
        );
        assert_eq!(
            search("prerequisite_of=(tag=top depth<=1)").await,
            search("linked_from_note=(tag=top)").await
        );
        // Only through `fa` notes: `d` is reached through `m`, which isn't one.
        assert_eq!(
            search("prerequisite_of=(tag=top via=(tag=fa))").await,
            ["a", "b", "c"]
        );
        assert_eq!(
            search("prerequisite_of=(via=(tag=fa) depth<=2 tag=top)").await,
            ["a", "b"]
        );
        // A note of the query itself only when a walk comes back to it.
        assert_eq!(search("prerequisite_of=(id=a)").await, ["a", "b", "c"]);
        assert_eq!(search("prerequisite_of=a").await, ["a", "b", "c"]);
        assert_eq!(search("dependent_of=(id=d)").await, ["m", "s", "x"]);
        assert_eq!(search("dependent_of=(id=d depth<=1)").await, ["m"]);
        assert_eq!(
            search("-prerequisite_of=(tag=top) -tag=top").await,
            ["u", "x"]
        );
        // Options apply to the whole query when it is in its own parentheses.
        assert_eq!(
            search("prerequisite_of=((tag=top or id=x) via=(tag=fa))").await,
            ["a", "b", "c"]
        );
        let error = Evaluator::new("prerequisite_of=(tag=top or id=x via=(tag=fa))")
            .get_note_ids(&pool)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("must apply to the whole query"), "{error}");
        // Walks nest.
        assert_eq!(
            search("prerequisite_of=(prerequisite_of=(tag=top depth<=1) depth<=1)").await,
            ["b", "d"]
        );
        for bad in [
            "prerequisite_of=(depth<=2)",
            "prerequisite_of=(tag=top depth<=0)",
            "prerequisite_of=(tag=top depth>2)",
            "prerequisite_of=(tag=top via=fa)",
            "prerequisite_of=(tag=top limit=2)",
            "prerequisite_of>(tag=top)",
            "via=(tag=fa)",
            "prerequisite_of=(tag=top or id=x via=(tag=fa))",
        ] {
            assert!(
                Evaluator::new(bad).get_note_ids(&pool).await.is_err(),
                "{bad} should be an error"
            );
        }

        // `x` says `s` builds on it, and `s` only mentions `m`: walks step from `s` up to `x`,
        // and no longer to `m` or `d`.
        let set_relation = async |from: &str, to: &str, relation: u8| {
            exec(&format!(
                "UPDATE note_link SET relation = {relation} WHERE parent_note_id = {} AND linked_note_id = {}",
                id(from),
                id(to)
            ))
            .await;
        };
        set_relation("x", "s", 1).await;
        set_relation("s", "m", 2).await;
        assert_eq!(
            search("prerequisite_of=(tag=top)").await,
            ["a", "b", "c", "x"]
        );
        assert_eq!(search("dependent_of=(id=d)").await, ["m"]);
        assert_eq!(search("dependent_of=(id=x)").await, ["s"]);
        // Plain link searches see every link, whatever its relation.
        assert_eq!(search("linked_from_note=(id=s)").await, ["a", "m"]);
        assert_eq!(search("link_relation=dependent").await, ["x"]);
        assert_eq!(search("link_relation=related").await, ["s"]);
        // `d`'s link matched no note, but it is still a prerequisite link.
        assert_eq!(
            search("link_relation=prerequisite").await,
            ["a", "b", "c", "d", "m", "s"]
        );
    }

    #[sqlx::test]
    async fn ranks_notes_found_by_words(
        pool_options: sqlx::sqlite::SqlitePoolOptions,
        options: sqlx::sqlite::SqliteConnectOptions,
    ) {
        let pool = crate::helpers::pool_with_regexp(pool_options, options).await;
        let exec = async |sql: &str| {
            sqlx::query(AssertSqlSafe(sql))
                .execute(&pool)
                .await
                .unwrap();
        };
        let id = |letters: &str| letters.parse::<NoteId>().unwrap().packed();
        exec("INSERT INTO parser (id, name, usn) VALUES (1, 'markdown', -1)").await;
        let notes = [
            ("a", "a dog sat on a mat"),
            ("b", "the cat and the dog"),
            ("c", "a cat sat on a mat"),
            ("d", "nothing here"),
        ];
        for (letters, data) in notes {
            exec(&format!(
                "INSERT INTO note (id, data, created_at, updated_at, custom_data, parser_id, usn) VALUES ({}, '{data}', 0, 0, '{{}}', 1, -1)",
                id(letters)
            ))
            .await;
        }
        let search = async |query: &str| {
            Evaluator::new(query)
                .get_note_ids(&pool)
                .await
                .unwrap()
                .into_iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
        };
        // The note with both words first
        assert_eq!(search("dog or cat").await, ["b", "a", "c"]);
        // A sort takes the place of relevance.
        assert_eq!(search("dog or cat sort_by_desc=id").await, ["c", "b", "a"]);
        // Quoted text in the middle of a word is found, though the index can't rank it.
        assert_eq!(search("\"og\" or cat").await, ["b", "c", "a"]);

        // The index follows edits, keywords and deletes.
        let indexed = async |words: &str| {
            let mut ids = sqlx::query_scalar::<_, i64>(
                "SELECT rowid FROM note_fts WHERE note_fts MATCH ? ORDER BY rowid",
            )
            .bind(words)
            .fetch_all(&pool)
            .await
            .unwrap();
            ids.dedup();
            ids
        };
        exec(&format!(
            "UPDATE note SET data = 'a dog and a dog' WHERE id = {}",
            id("d")
        ))
        .await;
        assert_eq!(indexed("dog").await, [id("a"), id("b"), id("d")]);
        exec(&format!(
            "INSERT INTO note_keyword (note_id, keyword, embedded) VALUES ({}, 'Felines', 0)",
            id("c")
        ))
        .await;
        assert_eq!(indexed("felines").await, [id("c")]);
        assert_eq!(indexed("cat").await, [id("b"), id("c")]);
        exec(&format!("DELETE FROM note WHERE id = {}", id("c"))).await;
        assert_eq!(indexed("felines OR cat").await, [id("b")]);
        exec(&format!(
            "DELETE FROM note_keyword WHERE note_id = {}",
            id("c")
        ))
        .await;
        assert_eq!(indexed("cat").await, [id("b")]);
    }

    #[sqlx::test]
    async fn sql_regexes_match_where_the_marked_ones_do(
        pool_options: sqlx::sqlite::SqlitePoolOptions,
        options: sqlx::sqlite::SqliteConnectOptions,
    ) {
        let pool = crate::helpers::pool_with_regexp(pool_options, options).await;
        let texts = [
            "cat",
            "a cat",
            "bobcat",
            "x_cat",
            "é cat",
            "écat",
            "-cat",
            "\u{301}cat",
            "dog\ncat",
            "\ncat",
            "ça cat",
            "Électron",
            "l'électron",
            "2²x",
            "a ²x",
            "_x",
            "3d",
            "a3d",
            "٣d",
        ];
        for word in ["cat", "électron", "_x", "3d", "²x", "٣d", "çat"] {
            let marked = compile_search_regex(&text_regex(word, true)).unwrap();
            for text in texts {
                let in_sql: bool = sqlx::query_scalar("SELECT ? REGEXP ?")
                    .bind(text)
                    .bind(sql_text_regex(word, true))
                    .fetch_one(&pool)
                    .await
                    .unwrap();
                assert_eq!(in_sql, marked.is_match(text), "`{word}` in {text:?}");
            }
        }
    }

    #[sqlx::test]
    async fn ranks_cards_found_by_words_only_when_asked(
        pool_options: sqlx::sqlite::SqlitePoolOptions,
        options: sqlx::sqlite::SqliteConnectOptions,
    ) {
        let pool = crate::helpers::pool_with_regexp(pool_options, options).await;
        let exec = async |sql: &str| {
            sqlx::query(AssertSqlSafe(sql))
                .execute(&pool)
                .await
                .unwrap();
        };
        exec("INSERT INTO parser (id, name, usn) VALUES (1, 'markdown', -1)").await;
        // (note, text, card, due)
        let cards = [
            ("a", "a dog sat on a mat", 1, 100),
            ("b", "the cat and the dog", 2, 300),
            ("b", "the cat and the dog", 3, 200),
            ("c", "a cat sat on a mat", 4, 50),
        ];
        for (letters, data, card, due) in cards {
            let note = letters.parse::<NoteId>().unwrap().packed();
            exec(&format!(
                "INSERT OR IGNORE INTO note (id, data, created_at, updated_at, custom_data, parser_id, usn) VALUES ({note}, '{data}', 0, 0, '{{}}', 1, -1)"
            ))
            .await;
            exec(&format!(
                r#"INSERT INTO card (id, note_id, "order", back_type, due, stability, difficulty,
                   desired_retention, state, custom_data, created_at, updated_at, usn, stability_fast) VALUES ({card}, {note}, {card}, 1, {due}, 1, 5, 0.9, 2, '{{}}', strftime('%s', 'now'), strftime('%s', 'now'), -1, 1)"#
            ))
            .await;
        }
        let search = async |evaluator: Evaluator<'_>| {
            evaluator
                .get_card_ids(&pool)
                .await
                .unwrap()
                .into_iter()
                .collect::<Vec<_>>()
        };
        // Note `b` has both words, and its cards tie, so they come in review order.
        assert_eq!(
            search(Evaluator::new("dog or cat").ranked()).await,
            [3, 2, 4, 1]
        );
        // Reviews keep the review order.
        assert_eq!(search(Evaluator::new("dog or cat")).await, [4, 1, 3, 2]);
        // A sort takes the place of relevance.
        assert_eq!(
            search(Evaluator::new("dog or cat sort_by_desc=c.id").ranked()).await,
            [4, 3, 2, 1]
        );
    }

    #[test]
    fn marks_where_the_text_matches() {
        let marks = |query: &str, text: &str| {
            let utf16 = text.encode_utf16().collect::<Vec<_>>();
            text_matches(&text_patterns(query), text)
                .into_iter()
                .map(|(start, end)| String::from_utf16(&utf16[start..end]).unwrap())
                .collect::<Vec<_>>()
        };
        let text = "Hot dogs: 12 cats, a fish, 😀 CAFÉ dog";
        // Touching matches are merged, and excluded terms and a link's query are not marked.
        assert_eq!(
            marks(
                r#"dog -cat "hot d" re:"\d+" linked_to_note=(fish) cafe"#,
                text
            ),
            ["Hot dog", "12", "CAFÉ", "dog"]
        );
        assert_eq!(marks("tag=math or (dog)", text), ["dog", "dog"]);
        assert_eq!(marks("og", text), Vec::<String>::new());
        assert_eq!(marks("dog (", text), Vec::<String>::new());
    }

    #[sqlx::test]
    async fn searches_custom_data(pool: SqlitePool) {
        sqlx::query("INSERT INTO parser (id, name, usn) VALUES (1, 'markdown', -1)")
            .execute(&pool)
            .await
            .unwrap();
        let notes = [
            ("a", r#"{"flag": true, "n": 0, "x": {"y": ["z", "zz"]}}"#),
            ("b", r#"{"flag": false, "s": ""}"#),
            ("c", "{}"),
            ("d", r#"{"flag": null, "a's key": 2}"#),
        ];
        for (letters, custom_data) in notes {
            sqlx::query(
                "INSERT INTO note (id, data, created_at, updated_at, custom_data, parser_id, usn) VALUES (?, '', 0, 0, ?, 1, -1)",
            )
            .bind(letters.parse::<NoteId>().unwrap())
            .bind(custom_data)
            .execute(&pool)
            .await
            .unwrap();
        }
        let search = async |query: &str| {
            Evaluator::new(query)
                .get_note_ids(&pool)
                .await
                .unwrap()
                .into_iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(search("custom_data.flag").await, ["a"]);
        assert_eq!(search("-custom_data.flag").await, ["b", "c", "d"]);
        assert_eq!(search("not custom_data.flag").await, ["b", "c", "d"]);
        // `0` and `""` are there.
        assert_eq!(search("custom_data.n or custom_data.s").await, ["a", "b"]);
        assert_eq!(search("custom_data.x.y[1]=zz").await, ["a"]);
        assert_eq!(search("-custom_data.x.y[1]=zz").await, ["b", "c", "d"]);
        assert_eq!(search("custom_data.flag=false").await, ["b"]);
        assert_eq!(search(r#"custom_data["a's key"]>=1"#).await, ["d"]);
    }

    #[test]
    fn test_sorting() {
        let inputs = vec![
            // Basic ascending sort on note field
            (
                "sort_by_asc=created_at",
                "SELECT DISTINCT n.id FROM note n ORDER BY n.created_at ASC, n.id ASC",
            ),
            // Basic descending sort on note field
            (
                "sort_by_desc=updated_at",
                "SELECT DISTINCT n.id FROM note n ORDER BY n.updated_at DESC, n.id ASC",
            ),
            // Sort by note id
            (
                "sort_by_asc=id",
                "SELECT DISTINCT n.id FROM note n ORDER BY n.id ASC",
            ),
            // Sort by card field (new cards have no stability/difficulty and come last)
            (
                "sort_by_asc=c.stability",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id ORDER BY ((CASE WHEN c.state != 0 THEN c.stability END)) IS NULL ASC, (CASE WHEN c.state != 0 THEN c.stability END) ASC, n.id ASC",
            ),
            // Sort by card due date
            (
                "sort_by_desc=c.due",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id ORDER BY c.due DESC, n.id ASC",
            ),
            // Sort by numeric card fields
            (
                "sort_by_asc=c.difficulty",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id ORDER BY ((CASE WHEN c.state != 0 THEN c.difficulty END)) IS NULL ASC, (CASE WHEN c.state != 0 THEN c.difficulty END) ASC, n.id ASC",
            ),
            (
                "sort_by_desc=c.desired_retention",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id ORDER BY c.desired_retention DESC, n.id ASC",
            ),
            // Sort by card id
            (
                "sort_by_asc=c.id",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id ORDER BY c.id ASC, n.id ASC",
            ),
            // Sort by card created_at
            (
                "sort_by_desc=c.created_at",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id ORDER BY c.created_at DESC, n.id ASC",
            ),
            // Sort by card count
            (
                "sort_by_asc=c.count",
                "SELECT DISTINCT n.id FROM note n ORDER BY (SELECT COUNT(*) FROM card c2 WHERE c2.note_id = n.id) ASC, n.id ASC",
            ),
            // Several fields in one sort
            (
                "sort_by_asc=c.due,c.stability sort_by_desc=\"created_at, id\"",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id ORDER BY c.due ASC, ((CASE WHEN c.state != 0 THEN c.stability END)) IS NULL ASC, (CASE WHEN c.state != 0 THEN c.stability END) ASC, n.created_at DESC, n.id DESC",
            ),
            // Multiple sorts
            (
                "sort_by_desc=c.stability sort_by_asc=c.id",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id ORDER BY ((CASE WHEN c.state != 0 THEN c.stability END)) IS NULL ASC, (CASE WHEN c.state != 0 THEN c.stability END) DESC, c.id ASC, n.id ASC",
            ),
            // Sort combined with WHERE clause
            (
                "tag=math sort_by_asc=created_at",
                "SELECT DISTINCT n.id FROM note n WHERE (EXISTS (SELECT 1 FROM note_tag nt JOIN tag t ON nt.tag_id = t.id WHERE nt.note_id = n.id AND (t.name LIKE 'math' OR t.name LIKE 'math:%')) OR EXISTS (SELECT 1 FROM card c2 JOIN card_tag ct ON ct.card_id = c2.id JOIN tag t ON ct.tag_id = t.id WHERE c2.note_id = n.id AND (t.name LIKE 'math' OR t.name LIKE 'math:%'))) ORDER BY n.created_at ASC, n.id ASC",
            ),
            (
                "c.stability>=2 sort_by_desc=c.due",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id WHERE c.stability >= 2 ORDER BY c.due DESC, n.id ASC",
            ),
            // Sort with linked_to_keyword field
            (
                "sort_by_asc=linked_to_keyword",
                "SELECT DISTINCT n.id FROM note n ORDER BY ((SELECT min(nl.searched_keyword) FROM note_link nl WHERE nl.parent_note_id = n.id)) IS NULL ASC, (SELECT min(nl.searched_keyword) FROM note_link nl WHERE nl.parent_note_id = n.id) ASC, n.id ASC",
            ),
            // Sort with parenthesis
            (
                "(tag=math and c.stability>=2) sort_by_asc=created_at",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id WHERE ((EXISTS (SELECT 1 FROM note_tag nt JOIN tag t ON nt.tag_id = t.id WHERE nt.note_id = n.id AND (t.name LIKE 'math' OR t.name LIKE 'math:%')) OR EXISTS (SELECT 1 FROM card c2 JOIN card_tag ct ON ct.card_id = c2.id JOIN tag t ON ct.tag_id = t.id WHERE c2.note_id = n.id AND (t.name LIKE 'math' OR t.name LIKE 'math:%'))) AND c.stability >= 2) ORDER BY n.created_at ASC, n.id ASC",
            ),
            // The following should be equivalent to the one above.
            (
                "tag=math and (c.stability>=2 sort_by_asc=created_at)",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id WHERE ((EXISTS (SELECT 1 FROM note_tag nt JOIN tag t ON nt.tag_id = t.id WHERE nt.note_id = n.id AND (t.name LIKE 'math' OR t.name LIKE 'math:%')) OR EXISTS (SELECT 1 FROM card c2 JOIN card_tag ct ON ct.card_id = c2.id JOIN tag t ON ct.tag_id = t.id WHERE c2.note_id = n.id AND (t.name LIKE 'math' OR t.name LIKE 'math:%'))) AND c.stability >= 2) ORDER BY n.created_at ASC, n.id ASC",
            ),
        ];

        for (input, expected_sql) in inputs {
            let evaluator = Evaluator::new(input);
            let query_str = evaluator
                .evaluate(EvaluatorReturnItemType::NoteIds)
                .unwrap();
            assert_eq!(
                query_str,
                expand_text(expected_sql),
                "Failed for input: {}",
                input
            );
        }
    }

    #[test]
    fn test_string_sorting() {
        let inputs = vec![
            // Sort by parser_name
            (
                "sort_by_asc=parser_name",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN parser p ON n.parser_id = p.id ORDER BY p.name ASC, n.id ASC",
            ),
            // Sort by keyword (subquery min, NULLs last)
            (
                "sort_by_desc=keyword",
                "SELECT DISTINCT n.id FROM note n ORDER BY ((SELECT min(nk.keyword) FROM note_keyword nk WHERE nk.note_id = n.id)) IS NULL ASC, (SELECT min(nk.keyword) FROM note_keyword nk WHERE nk.note_id = n.id) DESC, n.id ASC",
            ),
            // Sort by tag (subquery min across note & card tags, NULLs last)
            (
                "sort_by_asc=tag",
                "SELECT DISTINCT n.id FROM note n ORDER BY ((SELECT min(name) FROM (SELECT t.name FROM note_tag nt JOIN tag t ON nt.tag_id = t.id WHERE nt.note_id = n.id UNION ALL SELECT t.name FROM card c2 JOIN card_tag ct ON ct.card_id = c2.id JOIN tag t ON ct.tag_id = t.id WHERE c2.note_id = n.id))) IS NULL ASC, (SELECT min(name) FROM (SELECT t.name FROM note_tag nt JOIN tag t ON nt.tag_id = t.id WHERE nt.note_id = n.id UNION ALL SELECT t.name FROM card c2 JOIN card_tag ct ON ct.card_id = c2.id JOIN tag t ON ct.tag_id = t.id WHERE c2.note_id = n.id)) ASC, n.id ASC",
            ),
            // Sort by data
            (
                "sort_by_desc=data",
                "SELECT DISTINCT n.id FROM note n ORDER BY n.data DESC, n.id ASC",
            ),
        ];

        for (input, expected_sql) in inputs {
            let evaluator = Evaluator::new(input);
            let query_str = evaluator
                .evaluate(EvaluatorReturnItemType::NoteIds)
                .unwrap();
            assert_eq!(
                query_str,
                expand_text(expected_sql),
                "Failed for input: {}",
                input
            );
        }
    }

    #[test]
    fn test_limit() {
        let inputs = vec![
            // Basic limit
            (
                "limit=10",
                "SELECT DISTINCT n.id FROM note n ORDER BY n.id ASC LIMIT 10",
            ),
            // Limit combined with WHERE clause
            (
                "dog limit=5",
                "SELECT DISTINCT n.id FROM note n WHERE n.data REGEXP text(word dog) ORDER BY rank(\"dog\"*), n.id ASC LIMIT 5",
            ),
            // Limit combined with ORDER BY
            (
                "sort_by_asc=created_at limit=20",
                "SELECT DISTINCT n.id FROM note n ORDER BY n.created_at ASC, n.id ASC LIMIT 20",
            ),
            // Limit combined with WHERE and ORDER BY
            (
                "c.stability>=2 sort_by_desc=c.due limit=100",
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id WHERE c.stability >= 2 ORDER BY c.due DESC, n.id ASC LIMIT 100",
            ),
        ];

        for (input, expected_sql) in inputs {
            let evaluator = Evaluator::new(input);
            let query_str = evaluator
                .evaluate(EvaluatorReturnItemType::NoteIds)
                .unwrap();
            assert_eq!(
                query_str,
                expand_text(expected_sql),
                "Failed for input: {}",
                input
            );
        }
    }

    #[test]
    fn test_limit_per_or_branch() {
        let inputs = [
            // Two limited branches, card output uses review order by default
            (
                "(dog limit=5) or (c.state=0 limit=3)",
                EvaluatorReturnItemType::CardIds,
                "SELECT DISTINCT c.id FROM card c LEFT JOIN note n ON n.id = c.note_id WHERE (\
c.id IN (SELECT DISTINCT c.id FROM card c LEFT JOIN note n ON n.id = c.note_id WHERE n.data REGEXP text(word dog) ORDER BY c.due ASC, n.created_at ASC, c.id ASC LIMIT 5) OR \
c.id IN (SELECT DISTINCT c.id FROM card c LEFT JOIN note n ON n.id = c.note_id WHERE c.state = 0 /* new */ ORDER BY c.due ASC, n.created_at ASC, c.id ASC LIMIT 3)) ORDER BY c.due ASC, n.created_at ASC, c.id ASC",
            ),
            // A limited branch next to an unlimited one, note output orders by id by default
            (
                "(dog limit=5) or cat",
                EvaluatorReturnItemType::NoteIds,
                "SELECT DISTINCT n.id FROM note n WHERE (\
n.id IN (SELECT DISTINCT n.id FROM note n WHERE n.data REGEXP text(word dog) ORDER BY n.id ASC LIMIT 5) OR \
n.data REGEXP text(word cat)) ORDER BY rank(\"dog\"* OR \"cat\"*), n.id ASC",
            ),
            // A sort inside a limited branch picks which items the limit keeps, and a global
            // limit still caps the whole result
            (
                "(dog sort_by_desc=c.stability limit=2) or (cat limit=1) limit=10",
                EvaluatorReturnItemType::CardIds,
                "SELECT DISTINCT c.id FROM card c LEFT JOIN note n ON n.id = c.note_id WHERE (\
c.id IN (SELECT DISTINCT c.id FROM card c LEFT JOIN note n ON n.id = c.note_id WHERE n.data REGEXP text(word dog) ORDER BY ((CASE WHEN c.state != 0 THEN c.stability END)) IS NULL ASC, (CASE WHEN c.state != 0 THEN c.stability END) DESC, c.id ASC LIMIT 2) OR \
c.id IN (SELECT DISTINCT c.id FROM card c LEFT JOIN note n ON n.id = c.note_id WHERE n.data REGEXP text(word cat) ORDER BY c.due ASC, n.created_at ASC, c.id ASC LIMIT 1)) ORDER BY c.due ASC, n.created_at ASC, c.id ASC LIMIT 10",
            ),
            // Limited groups can nest
            (
                "((dog limit=1) or cat limit=4) or (c.state=2 limit=2)",
                EvaluatorReturnItemType::CardIds,
                "SELECT DISTINCT c.id FROM card c LEFT JOIN note n ON n.id = c.note_id WHERE (\
c.id IN (SELECT DISTINCT c.id FROM card c LEFT JOIN note n ON n.id = c.note_id WHERE (\
c.id IN (SELECT DISTINCT c.id FROM card c LEFT JOIN note n ON n.id = c.note_id WHERE n.data REGEXP text(word dog) ORDER BY c.due ASC, n.created_at ASC, c.id ASC LIMIT 1) OR \
n.data REGEXP text(word cat)) ORDER BY c.due ASC, n.created_at ASC, c.id ASC LIMIT 4) OR \
c.id IN (SELECT DISTINCT c.id FROM card c LEFT JOIN note n ON n.id = c.note_id WHERE c.state = 2 /* review */ ORDER BY c.due ASC, n.created_at ASC, c.id ASC LIMIT 2)) ORDER BY c.due ASC, n.created_at ASC, c.id ASC",
            ),
        ];
        for (input, output_type, expected_sql) in inputs {
            let query_str = Evaluator::new(input).evaluate(output_type).unwrap();
            assert_eq!(
                query_str,
                expand_text(expected_sql),
                "Failed for input: {}",
                input
            );
        }
    }

    #[test]
    fn sorts_and_limits_apply_to_their_parentheses() {
        let sql = |input| {
            Evaluator::new(input)
                .evaluate(EvaluatorReturnItemType::NoteIds)
                .unwrap()
        };
        let whole = sql("(dog or cat) sort_by_asc=created_at limit=5");
        assert_eq!(sql("dog limit=5 or cat sort_by_asc=created_at"), whole);
        assert_eq!(sql("dog or cat sort_by_asc=created_at limit=5"), whole);
        assert_eq!(sql("dog or limit=5 cat sort_by_asc=created_at"), whole);
    }

    #[test]
    fn test_limit_with_scope() {
        // The scope is applied inside each limited branch, before its LIMIT, and to the whole
        // result, so unlimited branches are scoped too.
        let query_str = Evaluator::new("(dog limit=5) or cat")
            .with_scope("c.due <= 100".to_string())
            .evaluate(EvaluatorReturnItemType::CardIds)
            .unwrap();
        assert_eq!(
            query_str,
            expand_text(
                "SELECT DISTINCT c.id FROM card c LEFT JOIN note n ON n.id = c.note_id WHERE (\
c.id IN (SELECT DISTINCT c.id FROM card c LEFT JOIN note n ON n.id = c.note_id WHERE n.data REGEXP text(word dog) AND (c.due <= 100) ORDER BY c.due ASC, n.created_at ASC, c.id ASC LIMIT 5) OR \
n.data REGEXP text(word cat)) AND (c.due <= 100) ORDER BY c.due ASC, n.created_at ASC, c.id ASC"
            )
        );

        // Note output needs the card join for a card-level scope.
        let query_str = Evaluator::new("dog")
            .with_scope("c.due <= 100".to_string())
            .evaluate(EvaluatorReturnItemType::NoteIds)
            .unwrap();
        assert_eq!(
            query_str,
            expand_text(
                "SELECT DISTINCT n.id FROM note n LEFT JOIN card c ON n.id = c.note_id WHERE n.data REGEXP text(word dog) AND (c.due <= 100) ORDER BY rank(\"dog\"*), n.id ASC"
            )
        );
    }

    #[test]
    fn test_limited_group_cloze_error() {
        let query_str_res = Evaluator::new(r#"(c.cloze~"x" limit=5) or dog"#)
            .evaluate(EvaluatorReturnItemType::CardIds);
        assert!(query_str_res.is_err());
    }

    #[test]
    fn test_to_dnf_keeps_limited_group_whole() {
        let tree = Parser::new(r#"(dog or cat limit=3) c.cloze~"x""#)
            .parse_expression()
            .unwrap();
        // Distributing would split the limited group into `dog` and `cat limit=3`.
        assert_eq!(to_dnf(tree).unwrap().len(), 1);
    }

    #[test]
    fn test_query_has_limit() {
        assert!(crate::search::query_has_limit("(dog limit=5) or cat"));
        assert!(crate::search::query_has_limit("dog limit=5"));
        assert!(!crate::search::query_has_limit("dog or cat"));
        assert!(!crate::search::query_has_limit("limited"));
        assert!(!crate::search::query_has_limit("(unterminated"));
    }

    #[test]
    fn test_limit_errors() {
        let inputs = [
            // Cannot use non-equal operator for limit
            "limit>=10",
            "limit~10",
            // Cannot negate limit
            "-limit=10",
            // limit can only be specified once
            "limit=10 limit=20",
            "(dog limit=5 limit=6) or cat",
            // Cannot negate a limited group
            "-(dog limit=5)",
        ];
        for input in inputs {
            let evaluator = Evaluator::new(input);
            let query_str_res = evaluator.evaluate(EvaluatorReturnItemType::NoteIds);
            assert!(
                query_str_res.is_err(),
                "Expected error for input: {}",
                input
            );
        }
    }

    #[test]
    fn test_sorting_errors() {
        let inputs = [
            // Cannot sort by boolean fields
            "sort_by_asc=c.suspended",
            "sort_by_desc=c.user_buried",
            // Cannot sort by json fields
            "sort_by_desc=custom_data",
            // Cannot use non-equal operator for sorting
            "sort_by_asc>=created_at",
            "sort_by_desc~c.stability",
            // A card has many ratings
            "sort_by_asc=c.rated",
            // A field missing from a list
            "sort_by_asc=c.due,",
            "sort_by_asc=c.due,,id",
            "sort_by_asc=c.due,c.suspended",
            // Invalid field name
            "sort_by_asc=invalid_field",
            "sort_by_asc=sort_by_asc",
            "sort_by_asc=sort_by_desc",
            // Cannot use certain operators for sorting
            "-sort_by_asc=linked_to_note",
            // `and` is fine since that is implictly used everywhere
            // Cannot use sort by inside grouping
            "c.stability>=2 or (a sort_by_asc=linked_to_note)",
            // NOTE: Even though this is equivalent to `(c.stability >=2 or a) sort_by_asc=linked_to_note`, this creates more confusion, so it is not allowed at the moment.
            "c.stability>=2 -(a sort_by_asc=linked_to_note)",
        ];
        for input in inputs {
            let evaluator = Evaluator::new(input);
            let query_str_res = evaluator.evaluate(EvaluatorReturnItemType::NoteIds);
            assert!(
                query_str_res.is_err(),
                "Expected error for input: {}",
                input
            );
        }
    }

    #[test]
    fn test_cloze_field_sql_generation() {
        // c.cloze conditions emit 1 (tautology) in SQL; other conditions still apply.
        // The parser join is needed when fetching cards for cloze filtering.
        let inputs = vec![
            (
                r#"c.cloze~"proof""#,
                "SELECT DISTINCT c.id FROM card c LEFT JOIN note n ON n.id = c.note_id WHERE 1 ORDER BY c.due ASC, n.created_at ASC, c.id ASC",
            ),
            (
                r#"c.cloze~"proof" AND c.suspended=false"#,
                "SELECT DISTINCT c.id FROM card c LEFT JOIN note n ON n.id = c.note_id WHERE (1 AND c.special_state IS NOT 1) ORDER BY c.due ASC, n.created_at ASC, c.id ASC",
            ),
        ];
        for (input, expected_sql) in inputs {
            let evaluator = Evaluator::new(input);
            let query_str = evaluator
                .evaluate(EvaluatorReturnItemType::CardIds)
                .unwrap();
            assert_eq!(
                query_str,
                expand_text(expected_sql),
                "Failed for input: {}",
                input
            );
        }
    }

    #[test]
    fn test_has_cloze_field() {
        let tree = Evaluator::new(r#"c.cloze~"test""#)
            .parser
            .parse_expression()
            .unwrap();
        assert!(has_cloze_field(&tree));

        let tree = Evaluator::new("c.stability>=2")
            .parser
            .parse_expression()
            .unwrap();
        assert!(!has_cloze_field(&tree));
    }

    #[test]
    fn test_extract_cloze_patterns() {
        let tree = Evaluator::new(r#"c.cloze~"proof""#)
            .parser
            .parse_expression()
            .unwrap();
        let patterns = extract_cloze_conditions(&tree).unwrap();
        assert_eq!(patterns.len(), 1);
        assert!(patterns[0].matches("a proof of X"));
        assert!(patterns[0].matches("a PRÖOF of X"));
        assert!(!patterns[0].matches("a lemma"));

        // Without quotes, it is the start of a word.
        let tree = Parser::new("c.cloze~roof").parse_expression().unwrap();
        let patterns = extract_cloze_conditions(&tree).unwrap();
        assert!(patterns[0].matches("a roofer"));
        assert!(!patterns[0].matches("a proof"));

        let tree = Evaluator::new(r#"c.cloze~re:"^#cl\[""#)
            .parser
            .parse_expression()
            .unwrap();
        let patterns = extract_cloze_conditions(&tree).unwrap();
        assert_eq!(patterns.len(), 1);
        assert!(patterns[0].matches("#cl[hidden]"));
        assert!(!patterns[0].matches("not a cloze"));
    }

    #[test]
    fn test_to_dnf() {
        // Simple literal — stays as one disjunct.
        let tree = Evaluator::new(r#"c.cloze~"proof""#)
            .parser
            .parse_expression()
            .unwrap();
        let disjuncts = to_dnf(tree).unwrap();
        assert_eq!(disjuncts.len(), 1);

        // AND — stays as one conjunction, not split.
        let tree = Evaluator::new(r#"c.cloze~"proof" AND c.suspended=false"#)
            .parser
            .parse_expression()
            .unwrap();
        let disjuncts = to_dnf(tree).unwrap();
        assert_eq!(disjuncts.len(), 1);

        // OR — two disjuncts.
        let tree = Evaluator::new(r#"c.cloze~"a" OR c.cloze~"b""#)
            .parser
            .parse_expression()
            .unwrap();
        let disjuncts = to_dnf(tree).unwrap();
        assert_eq!(disjuncts.len(), 2);

        // (A AND c.cloze~b) OR C — two disjuncts.
        let tree = Evaluator::new(r#"(c.stability>=2 AND c.cloze~"proof") OR c.suspended=false"#)
            .parser
            .parse_expression()
            .unwrap();
        let disjuncts = to_dnf(tree).unwrap();
        assert_eq!(disjuncts.len(), 2);
        // First disjunct contains cloze, second does not.
        assert!(has_cloze_field(&disjuncts[0]));
        assert!(!has_cloze_field(&disjuncts[1]));
    }

    #[test]
    fn test_cloze_sql_per_disjunct() {
        // Verify that each DNF disjunct produces the expected SQL.
        // OR query: each branch should generate its own SQL.
        let tree = Evaluator::new(r#"(c.stability>=2 AND c.cloze~"proof") OR c.suspended=false"#)
            .parser
            .parse_expression()
            .unwrap();
        let disjuncts = to_dnf(tree).unwrap();
        assert_eq!(disjuncts.len(), 2);

        let sql0 = Evaluator::build_query_from_tree(
            &disjuncts[0],
            EvaluatorReturnItemType::CardIds,
            false,
            None,
            None,
            false,
        )
        .unwrap();
        // Cloze becomes "1", stability condition stays.
        assert!(
            sql0.contains("c.stability"),
            "Expected stability in SQL: {sql0}"
        );
        assert!(
            !sql0.contains("proof"),
            "Cloze value must not appear in SQL: {sql0}"
        );

        let sql1 = Evaluator::build_query_from_tree(
            &disjuncts[1],
            EvaluatorReturnItemType::CardIds,
            false,
            None,
            None,
            false,
        )
        .unwrap();
        // Second disjunct is c.suspended=false — no cloze tautology at the WHERE level.
        assert!(
            sql1.contains("special_state"),
            "Expected suspended check in SQL: {sql1}"
        );
        assert!(
            !sql1.contains("WHERE 1"),
            "No bare tautology expected in cloze-free disjunct: {sql1}"
        );
    }

    #[sqlx::test]
    async fn cloze_searches_notes_negation_exact_limit_and_non_word_values(
        pool_options: sqlx::sqlite::SqlitePoolOptions,
        options: sqlx::sqlite::SqliteConnectOptions,
    ) {
        let pool = crate::helpers::pool_with_regexp(pool_options, options).await;
        let exec = async |sql: &str| {
            sqlx::query(AssertSqlSafe(sql))
                .execute(&pool)
                .await
                .unwrap();
        };
        exec("INSERT INTO parser (id, name, usn) VALUES (1, 'markdown', -1)").await;
        // `a`: 2 clozes separated by >500 bytes so card 2's cloze context doesn't include "Paris"
        // `b`: 1 cloze ("{{2024}}")
        // `c`: cardless note (no clozes)
        let spacer = " ".repeat(600);
        let note_a = format!("Capital {{{{Paris}}}}{spacer}{{{{Lyon}}}}");
        let notes = [
            ("a", note_a.as_str(), vec![(1, 100), (2, 200)]),
            ("b", "{{2024}}", vec![(3, 50)]),
            ("c", "Plain note without clozes", vec![]),
        ];
        for (letters, data, cards) in notes {
            let note_id = letters.parse::<NoteId>().unwrap().packed();
            exec(&format!(
                "INSERT INTO note (id, data, created_at, updated_at, custom_data, parser_id, usn) VALUES ({note_id}, '{data}', 0, 0, '{{}}', 1, -1)"
            ))
            .await;
            for (card_id, due) in cards {
                let order = if card_id == 2 { 2 } else { 1 };
                exec(&format!(
                    r#"INSERT INTO card (id, note_id, "order", back_type, due, stability, difficulty,
                       desired_retention, state, custom_data, created_at, updated_at, usn, stability_fast)
                       VALUES ({card_id}, {note_id}, {order}, 1, {due}, 1, 5, 0.9, 2, '{{}}', strftime('%s', 'now'), strftime('%s', 'now'), -1, 1)"#
                ))
                .await;
            }
        }

        let cards = async |q: &str| {
            Evaluator::new(q)
                .get_card_ids(&pool)
                .await
                .unwrap_or_else(|e| panic!("{q}: {e}"))
        };
        let note_ids = async |q: &str| {
            Evaluator::new(q)
                .get_note_ids(&pool)
                .await
                .unwrap_or_else(|e| panic!("{q}: {e}"))
                .into_iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
        };

        // Notes search works for `c.cloze` (both get_note_ids and page_ids).
        assert_eq!(note_ids("c.cloze~Paris").await, ["a"]);
        let (total, ids) = Evaluator::new("c.cloze~Paris")
            .page_ids(&pool, QueryReturnItemType::Notes, 0, 10)
            .await
            .unwrap();
        assert_eq!(total, 1);
        assert_eq!(ids, ["a".parse::<NoteId>().unwrap().packed()]);

        // Negation on Cards and Notes (exact complement, including cardless notes!).
        assert_eq!(cards("-c.cloze~Paris").await, [3, 2]);
        assert_eq!(cards("c.cloze!=Paris").await, [3, 1, 2]);
        assert_eq!(cards(r#"c.cloze!="{{2024}}""#).await, [1, 2]);
        assert_eq!(cards("-(c.cloze~Paris or c.cloze~2024)").await, [2]);
        assert_eq!(note_ids("-c.cloze~Paris").await, ["b", "c"]);
        assert_eq!(note_ids("-(c.cloze~Paris or c.cloze~2024)").await, ["c"]);

        // Exact match (`=`) vs contains (`~`).
        assert_eq!(cards(r#"c.cloze="{{2024}}""#).await, [3]);
        assert_eq!(cards(r#"c.cloze="Par""#).await, Vec::<i64>::new());
        assert_eq!(cards(r#"c.cloze~"Par""#).await, [1]);

        // Non-word values (`Integer`) work on `c.cloze`.
        assert_eq!(cards("c.cloze~2024").await, [3]);

        // Limit is applied AFTER cloze filtering, not before.
        assert_eq!(cards("c.cloze~Lyon limit=1").await, [2]);

        // Global ordering across OR branches + limit.
        assert_eq!(
            cards("c.cloze~Paris or c.cloze~2024 sort_by_desc=c.id limit=1").await,
            [3]
        );

        // Invalid regex in c.cloze returns LibraryError::Search.
        let err = Evaluator::new(r#"c.cloze~re:"[""#)
            .get_card_ids(&pool)
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            crate::Error::Library(LibraryError::Search { .. })
        ));

        // explain() works for c.cloze on both Cards and Notes.
        assert!(
            crate::search::explain("c.cloze~Paris", QueryReturnItemType::Notes)
                .unwrap()
                .contains("c.cloze")
        );
    }

    #[test]
    fn date_and_text_lexing_and_validation_fixes() {
        let eval_notes = |q: &str| Evaluator::new(q).evaluate(EvaluatorReturnItemType::NoteIds);

        // Dash-separated numbers and ISO-looking strings on non-date fields are text, not date errors.
        for ok in [
            "tag=1-2-3",
            "tag=10-20-30",
            "tag=-2026-10-17",
            "data~10-20-30",
            "keyword=2026-10-17T14:30:00Z",
            "keyword=2026-10-17T14:30",
            "tag=and",
            "tag=or",
            "keyword=AND",
            "tag=OR",
            "limit=0",
            "c.rated",
            "c.rated[!=today]",
            "link_relation=Dependent",
        ] {
            assert!(eval_notes(ok).is_ok(), "expected `{ok}` to succeed");
        }

        // Invalid combinations & edge cases are rejected cleanly.
        for bad in [
            "data~note[gir].created_at",
            "created_at~2026-10-17T14:30:00Z",
            "created_at~2026-10-17T14:30",
            r#"data~re:"[""#,
            "()",
            "tag=tag=b",
            "c.stability=1e500",
            "limit=9999999999999999999",
            "-((tag=a limit=5) or tag=b)",
            "sort_by_asc=linked_to_note",
            "sort_by_desc=linked_from_note",
            "sort_by_asc=prerequisite_of",
            "sort_by_desc=dependent_of",
            "link_relation=typo",
            "prerequisite_of=(tag=a depth<=2 depth<=3)",
            "prerequisite_of=(tag=a via=(tag=b) via=(tag=c))",
            "prerequisite_of=(tag=a via=())",
            "prerequisite_of=(tag=a -depth<=2)",
            "prerequisite_of>a",
            "linked_to_note>a",
        ] {
            assert!(eval_notes(bad).is_err(), "expected error for `{bad}`");
        }

        // Invalid regex is also rejected by explain() as LibraryError::Search.
        let explain_err =
            crate::search::explain(r#"data~re:"[""#, QueryReturnItemType::Notes).unwrap_err();
        assert!(matches!(
            explain_err,
            crate::Error::Library(LibraryError::Search { .. })
        ));

        // `id~gir` error mentions "a note id".
        let err = eval_notes("id~gir").unwrap_err().to_string();
        assert!(err.contains("a note id"), "unexpected error: {err}");

        // `link_relation` is documented in fields() with its values.
        let lr = crate::search::fields()
            .into_iter()
            .find(|f| f.name == "link_relation")
            .expect("link_relation in fields()");
        assert_eq!(lr.values, ["prerequisite", "dependent", "related"]);

        // `reads_positions` detects quoted `"position"` and `field_reads_positions` handles extra_sort.
        assert!(reads_positions(
            &Parser::new(r#"sort_by_asc="position""#)
                .parse_expression()
                .unwrap()
        ));
        assert!(field_reads_positions("position"));
    }

    #[test]
    fn escaping_and_quoting_round_trips() {
        use std::borrow::Cow;

        // Escaped backslash before closing quote, escaped quote, and raw strings.
        let tree = Parser::new(r#"data="a\\b""#).parse_expression().unwrap();
        assert_eq!(
            tree,
            TokenTree::Cons(
                Op::Equal,
                vec![
                    TokenTree::Atom(Atom::Field(Cow::Borrowed("data")), Span::default()),
                    TokenTree::Atom(Atom::String(Cow::Borrowed(r"a\b")), Span::default()),
                ]
            )
        );
        let tree = Parser::new(r#"data="a\\\"b""#).parse_expression().unwrap();
        assert_eq!(
            tree,
            TokenTree::Cons(
                Op::Equal,
                vec![
                    TokenTree::Atom(Atom::Field(Cow::Borrowed("data")), Span::default()),
                    TokenTree::Atom(Atom::String(Cow::Borrowed(r#"a\"b"#)), Span::default()),
                ]
            )
        );
        let tree = Parser::new(r##"data=#"foo\"#"##)
            .parse_expression()
            .unwrap();
        assert_eq!(
            tree,
            TokenTree::Cons(
                Op::Equal,
                vec![
                    TokenTree::Atom(Atom::Field(Cow::Borrowed("data")), Span::default()),
                    TokenTree::Atom(Atom::String(Cow::Borrowed(r"foo\")), Span::default()),
                ]
            )
        );
        // Adjacent unquoted word between quoted strings stays Atom::Word, not Atom::String.
        let tree = Parser::new(r#""a"word"b""#).parse_expression().unwrap();
        assert_eq!(
            tree.to_string(),
            r#"(and (and (~  "a") (~  word)) (~  "b"))"#
        );
    }

    #[sqlx::test]
    async fn multicard_negation_parenthesized_limit_sorting_depth_and_unicode(
        pool_options: sqlx::sqlite::SqlitePoolOptions,
        options: sqlx::sqlite::SqliteConnectOptions,
    ) {
        let pool = crate::helpers::pool_with_regexp(pool_options, options).await;
        let exec = async |sql: &str| {
            sqlx::query(AssertSqlSafe(sql))
                .execute(&pool)
                .await
                .unwrap();
        };
        let id = |letters: &str| letters.parse::<NoteId>().unwrap().packed();
        exec("INSERT INTO parser (id, name, usn) VALUES (1, 'markdown', -1)").await;
        exec("INSERT INTO tag (id, name, description, auto_delete, created_at, updated_at, usn, reschedule) VALUES (1, 'filtered', '', 0, strftime('%s', 'now'), strftime('%s', 'now'), -1, 1)").await;
        exec("INSERT INTO tag (id, name, description, auto_delete, created_at, updated_at, usn, reschedule) VALUES (2, 'alpha', '', 0, strftime('%s', 'now'), strftime('%s', 'now'), -1, 1)").await;

        // `a`: 2 cards (1 review with card_tag `filtered`, 2 new with stability=0)
        // `b`: 1 review card (stability=5, reviewed later than `a`), links to `c`
        // `c`: cardless note with NFD + Vietnamese + Greek + Cyrillic + number text, links to `d`
        // `d`: cardless note
        let nfd_text = "cafe\u{0301} tiếng αθήνα ёж 2024";
        for (letters, data, created_at) in [
            ("a", "first note", 100),
            ("b", "second note", 200),
            ("c", nfd_text, 300),
            ("d", "fourth note", 400),
        ] {
            sqlx::query(
                "INSERT INTO note (id, data, created_at, updated_at, custom_data, parser_id, usn) VALUES (?, ?, ?, ?, '{}', 1, -1)",
            )
            .bind(id(letters))
            .bind(data)
            .bind(created_at)
            .bind(created_at)
            .execute(&pool)
            .await
            .unwrap();
        }
        // Cards for `a` (id=1 review, id=2 new) and `b` (id=3 review).
        exec(&format!(
            r#"INSERT INTO card (id, note_id, "order", back_type, due, stability, difficulty,
               desired_retention, state, custom_data, created_at, updated_at, usn, stability_fast)
               VALUES (1, {}, 1, 1, 50, 2.0, 5.0, 0.9, 2, '{{}}', 100, 100, -1, 2.0),
                      (2, {}, 2, 1, 10, 0.0, 0.0, 0.9, 0, '{{}}', 100, 100, -1, 0.0),
                      (3, {}, 1, 1, 60, 5.0, 3.0, 0.9, 2, '{{}}', 200, 200, -1, 5.0)"#,
            id("a"),
            id("a"),
            id("b")
        ))
        .await;
        exec("INSERT INTO card_tag (card_id, tag_id) VALUES (1, 1)").await;
        exec(&format!(
            "INSERT INTO note_tag (note_id, tag_id) VALUES ({}, 2)",
            id("b")
        ))
        .await;
        exec("INSERT INTO review_log (card_id, reviewed_at, kind, rating, scheduler_name, previous_state, custom_data, usn) VALUES (1, 1000, 0, 3, 'fsrs', 2, '{}', -1), (3, 2000, 0, 3, 'fsrs', 2, '{}', -1)").await;
        // Link chain: a -> b -> c -> d
        for (order, (from, to)) in [("a", "b"), ("b", "c"), ("c", "d")].into_iter().enumerate() {
            exec(&format!(
                r#"INSERT INTO note_link (parent_note_id, linked_note_id, "order", searched_keyword, relation) VALUES ({}, {}, {order}, 'k', 0)"#,
                id(from),
                id(to)
            ))
            .await;
        }

        let notes = async |q: &str| {
            Evaluator::new(q)
                .get_note_ids(&pool)
                .await
                .unwrap_or_else(|e| panic!("{q}: {e}"))
                .into_iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
        };

        // Multi-card note `a` has card 1 tagged `filtered` and card 2 untagged: `-tag=filtered` must exclude `a`.
        assert_eq!(notes("tag=filtered").await, ["a"]);
        assert_eq!(notes("-tag=filtered").await, ["b", "c", "d"]);

        // Cardless notes `c` and `d` match `-c.state=new` and `-c.due<=today`.
        assert_eq!(notes("-c.state=new").await, ["b", "c", "d"]);
        assert_eq!(notes("-c.due<=today").await, ["c", "d"]);

        // Parenthesized limit inside AND.
        assert_eq!(
            notes("-tag=alpha and (sort_by_asc=id limit=2)").await,
            ["a"]
        );

        // Exact `depth=2` vs `depth<=2`.
        assert_eq!(notes("prerequisite_of=(id=a depth=2)").await, ["c"]);
        assert_eq!(notes("prerequisite_of=(id=a depth<=2)").await, ["b", "c"]);

        // Bare `c.rated` and nested `c.rated[>=note[...].created_at]` + missing ref check.
        assert_eq!(
            Evaluator::new("c.rated").get_card_ids(&pool).await.unwrap(),
            [1, 3]
        );
        assert_eq!(
            Evaluator::new("c.rated[>=note[a].created_at]")
                .get_card_ids(&pool)
                .await
                .unwrap(),
            [1, 3]
        );
        assert!(
            Evaluator::new("c.rated[>=note[zzzzz].created_at]")
                .get_card_ids(&pool)
                .await
                .is_err()
        );

        // `sort_by_asc=c.stability` and `sort_by_desc=c.stability` put new card 2 last.
        assert_eq!(
            Evaluator::new("sort_by_asc=c.stability")
                .get_card_ids(&pool)
                .await
                .unwrap(),
            [1, 3, 2]
        );
        assert_eq!(
            Evaluator::new("sort_by_desc=c.stability")
                .get_card_ids(&pool)
                .await
                .unwrap(),
            [3, 1, 2]
        );

        // `sort_by_desc=c.reviewed` on Notes orders by latest review across all cards of each note.
        assert_eq!(
            notes("id=a or id=b sort_by_desc=c.reviewed").await,
            ["b", "a"]
        );

        // `sort_by_asc=tag` includes card_tag (`a` has `filtered`, `b` has `alpha`, `c`/`d` untagged last).
        assert_eq!(notes("sort_by_asc=tag").await, ["b", "a", "c", "d"]);

        // Unicode NFD, Vietnamese, Greek, Cyrillic, and numeric text matching.
        for q in ["cafe", "tieng", "αθηνα", "еж", "data~2024"] {
            assert_eq!(notes(q).await, ["c"], "failed query `{q}`");
            assert!(
                !text_matches(&text_patterns(q), nfd_text).is_empty(),
                "text_matches failed for `{q}`"
            );
        }
        assert!(relevance_match(&Parser::new("data~2024").parse_expression().unwrap()).is_some());
    }
}
