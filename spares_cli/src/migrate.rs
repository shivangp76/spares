use std::path::Path;
use std::path::PathBuf;
use std::time::Instant;

use clap::Args;
use reqwest::Client;
use reqwest::StatusCode;
use serde_json::Value;
use spares_core::adapters::SrsAdapter;
use spares_core::adapters::impls::anki::AnkiAdapter;
use spares_core::adapters::impls::anki::apkg::ImportApkgResponse;
use spares_core::adapters::impls::anki::profile;
use spares_core::adapters::migration::MigrationData;
use spares_core::parsers::NotePart;
use spares_core::parsers::find_parser;
use spares_core::parsers::get_all_parsers;
use spares_core::parsers::get_cards;
use spares_core::schema::note::NotesSelector;
use spares_core::schema::note::RenderNotesRequest;
use sqlx::SqlitePool;

use crate::utils::ensure_ok;
use crate::utils::with_spinner;

#[derive(Args, Debug)]
pub(crate) struct MigrateArgs {
    /// The program to import from: `anki`
    #[arg(short, long, default_value = "anki")]
    pub(crate) adapter: String,
    /// Import everything from Anki on this machine: notes, media, review history and settings.
    /// Close Anki first. Name the profile if there are several, as in `--profile "User 1"`
    #[arg(long, value_name = "NAME", num_args = 0..=1, default_missing_value = "")]
    #[arg(conflicts_with = "apkg")]
    pub(crate) profile: Option<String>,
    /// Import an Anki package directly, of decks (`.apkg`) or a whole collection (`.colpkg`): its
    /// notes, media, review history and settings, without needing Anki or `AnkiConnect` running
    #[arg(long)]
    pub(crate) apkg: Option<PathBuf>,
    /// With `--profile` or `--apkg`, skip importing Anki's review history so all cards start as
    /// new (they keep their flags, and stay suspended or buried)
    #[arg(long)]
    pub(crate) no_history: bool,
    /// With `--profile` or `--apkg`, leave out Anki's deck options and preferences. Settings you
    /// have changed in spares are never overwritten either way
    #[arg(long)]
    pub(crate) no_settings: bool,
    /// With `--profile` or `--apkg`, add this tag to every imported note
    #[arg(long)]
    pub(crate) tag: Option<String>,
    /// Print what would be imported, and change nothing in spares or Anki
    #[arg(short, long)]
    pub(crate) dry_run: bool,
}

/// What to import of an Anki package
pub(crate) struct PackageOptions<'a> {
    pub(crate) with_history: bool,
    pub(crate) with_settings: bool,
    pub(crate) tag: Option<&'a str>,
    pub(crate) dry_run: bool,
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(extension))
}

/// Whether `spares import` was given Anki packages (`.apkg` or `.colpkg`), which it imports as such. Packages
/// and other files together are an error, as a package isn't a file of notes.
pub(crate) fn are_anki_packages(files: &[PathBuf]) -> Result<bool, String> {
    let is_package = |f: &PathBuf| has_extension(f, "apkg") || has_extension(f, "colpkg");
    let packages = files.iter().filter(|f| is_package(f)).count();
    if packages > 0 && packages < files.len() {
        return Err(
            "Import Anki packages (.apkg, .colpkg) on their own, apart from files of notes"
                .to_string(),
        );
    }
    Ok(packages > 0)
}

/// Imports an Anki package through the host's `POST /api/notes/import/apkg` endpoint.
pub(crate) async fn import_apkg_file(
    base_url: &str,
    client: &Client,
    path: &Path,
    options: &PackageOptions<'_>,
) -> Result<(), String> {
    let bytes =
        std::fs::read(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    let collection = has_extension(path, "colpkg");
    let name = path.display().to_string();
    import_package(base_url, client, bytes, collection, &name, options).await
}

/// Imports everything in an Anki profile of this machine (the only one, if `name` is empty)
pub(crate) async fn import_profile(
    base_url: &str,
    client: &Client,
    name: &str,
    options: &PackageOptions<'_>,
) -> Result<(), String> {
    let base = profile::base_dir().ok_or("Found no directory Anki would keep its data in")?;
    let found = profile::find(&base, name)?;
    let bytes = with_spinner("Reading Anki's collection", async {
        profile::package(&found)
    })
    .await?;
    let name = format!("Anki's profile \"{}\"", found.name);
    import_package(base_url, client, bytes, true, &name, options).await
}

/// Imports the Anki package `bytes`, of a whole collection if `collection`, called `name`
async fn import_package(
    base_url: &str,
    client: &Client,
    bytes: Vec<u8>,
    collection: bool,
    name: &str,
    options: &PackageOptions<'_>,
) -> Result<(), String> {
    let &PackageOptions {
        with_history,
        with_settings,
        tag,
        dry_run,
    } = options;
    let mut query: Vec<(&str, String)> = vec![
        ("with_history", with_history.to_string()),
        ("with_settings", with_settings.to_string()),
        ("collection", collection.to_string()),
        ("dry_run", dry_run.to_string()),
    ];
    if let Some(tag) = tag {
        query.push(("tag", tag.to_string()));
    }
    let url = format!("{base_url}/api/notes/import/apkg");
    let label = if dry_run {
        "Checking Anki package"
    } else {
        "Importing Anki package"
    };
    let res: ImportApkgResponse = with_spinner(label, async {
        let response = client
            .post(url)
            .query(&query)
            .body(bytes)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if response.status() == StatusCode::PAYLOAD_TOO_LARGE {
            return Err(
                "The package is larger than the server takes. Raise `[limits] sync_body_mb` in \
                 its host.toml if that is under 1024, or export a deck at a time from Anki"
                    .to_string(),
            );
        }
        let response = ensure_ok(response).await.map_err(|e| e.to_string())?;
        response.json().await.map_err(|e| e.to_string())
    })
    .await?;

    let verb = if dry_run { "Would import" } else { "Imported" };
    println!(
        "{verb} {} note(s), {} card(s), {} review(s), and {} media file(s) from {name}.",
        res.note_count, res.card_count, res.review_count, res.media_count,
    );
    if res.duplicate_notes > 0 {
        println!(
            "Left out {} note(s) imported from it before.",
            res.duplicate_notes
        );
    }
    if res.skipped_notes > 0 {
        println!("Skipped {} note(s).", res.skipped_notes);
    }
    if !res.parsers_added.is_empty() {
        let verb = if dry_run { "Would add" } else { "Added" };
        println!("{verb} parser(s): {}", res.parsers_added.join(", "));
    }
    let verb = if dry_run { "Would set" } else { "Set" };
    for (heading, settings) in [
        (format!("{verb} from Anki's settings:"), &res.settings_set),
        (
            "Kept your settings, where Anki has others:".to_string(),
            &res.settings_kept,
        ),
        (
            "Not carried over as they were:".to_string(),
            &res.settings_notes,
        ),
    ] {
        if !settings.is_empty() {
            println!("\n{heading}");
            for setting in settings {
                println!("  {setting}");
            }
        }
    }
    for warning in &res.warnings {
        eprintln!("Warning: {warning}");
    }
    Ok(())
}

fn migration_func(
    MigrationData {
        front,
        back,
        parser_name,
        is_suspended,
    }: MigrationData,
) -> (String, String) {
    let new_front = front;
    let new_back = back;

    let effective_parser = if parser_name.trim().is_empty() {
        "markdown"
    } else {
        parser_name.as_str()
    };
    let parser = find_parser(effective_parser, &get_all_parsers())
        .or_else(|_| find_parser("markdown", &get_all_parsers()))
        .unwrap();

    if new_back.is_empty() {
        return (new_front, new_back);
    }

    // Try to parse note by joining front and back
    let temp_note_data = format!("{}{}", new_front, new_back);
    let mut cards =
        get_cards(parser.as_ref(), None, temp_note_data.as_str(), false, false).unwrap_or_default();
    if cards.is_empty() {
        let note_settings_keys = parser.note_settings_keys();
        let cloze_settings_keys = parser.cloze_settings_keys();
        // Since no cards were parsed, the cloze is missing.
        // Add cloze wrapper and ordering to `back`.
        let cloze_settings_string = if is_suspended {
            format!(
                "{}{}",
                cloze_settings_keys.is_suspended, note_settings_keys.settings_key_value_delim
            )
        } else {
            String::new()
        };
        let (cloze_prefix, cloze_suffix) = parser.construct_cloze(cloze_settings_string.as_str());
        let note_data = format!("{}{}{}{}", new_front, cloze_prefix, new_back, cloze_suffix);
        // Get cards again, adding the order as well
        cards = get_cards(parser.as_ref(), None, &note_data, true, false).unwrap_or_default();
    }
    let Some(card) = cards.first() else {
        return (new_front, new_back);
    };
    let first_cloze_index = card
        .data
        .iter()
        .position(|p| matches!(*p, NotePart::ClozeStart(_)))
        .unwrap_or(card.data.len());
    let new_front =
        AnkiAdapter::note_parts_to_data(&card.data[..first_cloze_index], parser.as_ref());
    let new_back =
        AnkiAdapter::note_parts_to_data(&card.data[first_cloze_index..], parser.as_ref());
    (new_front, new_back)
}

async fn call_render_notes(client: &Client, base_url: &str, dry_run: bool) -> Result<(), String> {
    let start = Instant::now();
    let url = format!("{}/api/notes/generate_files", base_url);
    let request = RenderNotesRequest {
        selector: NotesSelector::All,
        immutable_note_ids: None,
        overridden_output_raw_dir: None,
        include_linked_notes: true,
        include_cards: true,
        generate_rendered: false,
        force_generate_rendered: false,
    };
    if dry_run {
        println!("{:?}", request);
    } else {
        let response = with_spinner("Rendering notes", client.post(url).json(&request).send())
            .await
            .map_err(|e| format!("{}", e))?;
        let status = response.status();
        if status != StatusCode::OK {
            let body: Value = response.json().await.map_err(|e| format!("{}", e))?;
            return Err(body.to_string());
        }
    }
    let duration = start.elapsed();
    println!("Notes render duration: {:?}", duration);
    Ok(())
}

pub(crate) async fn migrate_from_adapter(
    base_url: &str,
    spares_pool: &SqlitePool,
    client: &Client,
    adapter: &mut dyn SrsAdapter,
    dry_run: bool,
) -> Result<(), String> {
    let start = Instant::now();
    adapter
        .migrate(client, base_url, spares_pool, Some(migration_func), dry_run)
        .await
        .map_err(|e| format!("{}", e))?;

    // Render notes after adding spares id, so in case the migration is aborted, the data can still be recovered.
    call_render_notes(client, base_url, dry_run).await?;

    let duration = start.elapsed();
    println!("\nTotal duration: {:?}", duration);

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::are_anki_packages;

    #[test]
    fn packages_are_imported_on_their_own() {
        let paths = |names: &[&str]| names.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(
            are_anki_packages(&paths(&["a.apkg", "B.APKG", "c.colpkg"])),
            Ok(true)
        );
        assert_eq!(
            are_anki_packages(&paths(&["notes.md", "more.zip"])),
            Ok(false)
        );
        assert_eq!(are_anki_packages(&paths(&[])), Ok(false));
        assert!(are_anki_packages(&paths(&["a.apkg", "notes.md"])).is_err());
    }
}
