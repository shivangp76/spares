//! Adapters let spares interface with different spaced repetition software. Spares ships with an
//! adapter for Anki and for spares itself ([`impls`]).

use std::collections::BTreeMap;

use async_trait::async_trait;
use chrono::DateTime;
use chrono::Utc;
#[cfg(not(target_family = "wasm"))]
use migration::MigrationFunc;
#[cfg(not(target_family = "wasm"))]
use sqlx::SqlitePool;

use crate::AdapterErrorKind;
use crate::Error;
use crate::LibraryError;
use crate::model::NoteId;
use crate::parsers::NoteSettings;
use crate::parsers::Parseable;

pub mod impls;
pub mod migration;

#[cfg_attr(target_family = "wasm", async_trait(?Send))]
#[cfg_attr(not(target_family = "wasm"), async_trait)]
pub trait SrsAdapter: Send + Sync {
    fn get_adapter_name(&self) -> &'static str;

    /// Imports the adapter's collection into spares once: its notes, through the server at
    /// `base_url`, and their review history, into `spares_pool`. Later changes are synced through
    /// the adapter's branch in the notes repository instead (see [`crate::notes_vcs::anki`]).
    #[cfg(not(target_family = "wasm"))]
    async fn migrate(
        &mut self,
        client: &reqwest::Client,
        base_url: &str,
        spares_pool: &SqlitePool,
        migration_function: Option<MigrationFunc>,
        dry_run: bool,
    ) -> Result<(), Error>;

    // NOTE: notes is NOT `Vec<(NoteSettings, Vec<CardData>)>` since spares just take the `note_data: String`. Other adapters can call `parser.get_cards(note_data)` to get `Vec<CardData>`. Note that the cards are already validated, even though they are not passed as a parameter.
    async fn process_data(
        &mut self,
        notes: Vec<(NoteSettings, Option<String>)>,
        parser: &dyn Parseable,
        dry_run: bool,
        quiet: bool,
        at: DateTime<Utc>,
        live_update_note_ids: Vec<NoteId>,
    ) -> Result<(), Error>;

    /// For live-mode imports, query the DB for the `note_id` of a block with the given
    /// `live_sync_name` and `block_order`. Returns `None` if no such note exists (should
    /// be created as new). Default returns `None` (non-spares adapters don't support live notes).
    #[allow(unused_variables)]
    async fn find_live_note_by_block_order(
        &self,
        live_sync_name: &str,
        block_order: i64,
    ) -> Result<Option<NoteId>, Error> {
        Ok(None)
    }

    /// The notes of the live sync group `live_sync_name`, by block order. Default returns none
    /// (non-spares adapters don't support live notes).
    #[allow(unused_variables)]
    async fn live_notes(&self, live_sync_name: &str) -> Result<BTreeMap<i64, NoteId>, Error> {
        Ok(BTreeMap::new())
    }

    /// The `live_sync_name` of note `note_id`, or `None` if it is not a live note. Default returns
    /// `None` (non-spares adapters don't support live notes).
    #[allow(unused_variables)]
    async fn get_live_sync_name(&self, note_id: NoteId) -> Result<Option<String>, Error> {
        Ok(None)
    }
}

pub fn get_adapter_from_string(adapter_str: &str) -> Result<Box<dyn SrsAdapter>, Error> {
    let all_adapters: Vec<fn() -> Box<dyn SrsAdapter>> = get_all_adapters();
    let matching_adapters: Vec<fn() -> Box<dyn SrsAdapter>> = all_adapters
        .into_iter()
        .filter(|p| adapter_str == p().get_adapter_name())
        .collect();
    if matching_adapters.is_empty() {
        return Err(Error::Library(LibraryError::Adapter(
            AdapterErrorKind::NotFound(adapter_str.to_string()),
        )));
    }
    Ok(matching_adapters[0]())
}

pub fn get_all_adapters() -> Vec<fn() -> Box<dyn SrsAdapter>> {
    // NOTE: Add adapter here
    vec![
        #[cfg(not(target_family = "wasm"))]
        || Box::new(impls::anki::AnkiAdapter::new()),
        || {
            Box::new(impls::spares::SparesAdapter::new(
                impls::spares::SparesRequestProcessor::Server,
            ))
        },
    ]
}

#[cfg(test)]
mod tests {
    use itertools::Itertools;

    use super::*;

    #[test]
    fn test_adapters_validation() {
        let all_adapters = get_all_adapters();
        assert!(!all_adapters.is_empty(), "no adapters registered");
        let mut all_adapter_names = Vec::new();
        for adapter_fn in all_adapters {
            let adapter = adapter_fn();
            all_adapter_names.push(adapter.get_adapter_name());
        }
        assert_eq!(
            all_adapter_names.len(),
            all_adapter_names.iter().unique().count()
        );
    }
}
