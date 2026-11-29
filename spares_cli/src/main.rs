mod args;
mod card;
mod card_info;
mod chart;
mod config;
mod deploy;
mod event;
mod goal;
mod graph;
mod history;
mod import;
mod json_output;
mod keyword;
#[cfg(feature = "language-tools")]
mod language_tools;
mod link;
mod local;
mod login;
mod migrate;
mod note;
mod notes_vcs;
mod parser;
mod review;
mod saved_search;
mod search;
mod statistics;
mod steps;
mod sync;
mod tag;
mod tree;
mod utils;
mod view;

use std::str::FromStr;
use std::sync::Arc;

use args::Cli;
use args::Commands;
use clap::CommandFactory;
use clap::Parser;
use miette::Error;
use miette::IntoDiagnostic;
use miette::miette;
use reqwest::Client;
use reqwest::header::AUTHORIZATION;
use reqwest::header::HeaderMap;
use reqwest::header::HeaderValue;
use spares_core::adapters::get_adapter_from_string;
use spares_core::config::host_client;
use spares_core::config::set_host_client;
use spares_core::parsers::find_parser;
use spares_core::parsers::get_all_parsers;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::sqlite::SqlitePoolOptions;
use sync::sync_notes;

#[tokio::main]
async fn main() {
    // A Typst worker serves renders and exits (see `spares_core::render::init_typst_workers`).
    spares_core::render::init_typst_workers();
    // Answers shell completion requests (COMPLETE=zsh) and exits.
    clap_complete::CompleteEnv::with_factory(Cli::command).complete();
    env_logger::init();

    let args = Cli::parse();
    let res = process_args(args).await;
    if let Err(e) = res {
        eprintln!("{:?}", e);
        std::process::exit(1);
    }
}

/// The client for the host, sending its device token (see [`host_client`]).
fn local_client() -> Result<Client, Error> {
    client_with_key(host_client().token.as_deref())
}

/// A client sending this device token, if any.
fn client_with_key(key: Option<&str>) -> Result<Client, Error> {
    let mut headers = HeaderMap::new();
    if let Some(key) = key {
        let mut value = HeaderValue::from_str(&format!("Bearer {key}")).into_diagnostic()?;
        value.set_sensitive(true);
        headers.insert(AUTHORIZATION, value);
    }
    Client::builder()
        .default_headers(headers)
        .build()
        .into_diagnostic()
}

#[allow(clippy::too_many_lines, reason = "one arm per command")]
async fn process_args(args: Cli) -> Result<(), Error> {
    let Cli { host, command } = args;
    let command = match command {
        Commands::Host(host_args) => {
            return spares_server::host::admin::run(host_args)
                .await
                .map_err(|e| miette!("{e}"));
        }
        command => command,
    };
    let root = spares_server::host::default_root();
    let credentials = login::Credentials::read();
    let explicit_host = host.is_some();
    set_host_client(local::host_client(host, &root, &credentials).map_err(|e| miette!("{e}"))?);
    let command = match command {
        Commands::Login(args) => {
            let local = if args.host.is_some() || explicit_host {
                host_client().base_url
            } else {
                local::local_host(&root).map_err(|e| miette!("{e}"))?
            };
            return login::login(args, &local).await;
        }
        Commands::Logout(args) => return login::logout(args, &host_client().base_url).await,
        command => command,
    };
    // The collection on this machine, for the commands that work on its files
    let collection = local::collection(&root, &credentials).await;
    match &collection {
        Ok(collection) => spares_core::collection::set_default(Some(Arc::clone(collection))),
        Err(reason) => local::explain_missing_collection(reason.clone()),
    }
    let local_collection = || collection.clone().map_err(|e| miette!("{e}"));
    let base_url = host_client().base_url;
    let client = local_client()?;
    let local_env = || local_collection().map(|collection| local::LocalEnv::new(&collection));

    match command {
        Commands::Parser(parser_args) => {
            // Templates are files of the collection on this machine
            if matches!(parser_args.command, args::ParserCommands::Template { .. }) {
                local_collection()?;
            }
            parser::handle(parser_args, &base_url, &client).await
        }
        Commands::Tag(tag_args) => tag::handle(tag_args, &base_url, &client).await,
        Commands::Note(note_args) => note::handle(note_args, &base_url, &client).await,
        Commands::Card(card_args) => card::handle(card_args, &base_url, &client).await,
        Commands::Link(link_args) => link::handle(link_args, &base_url, &client).await,
        Commands::Keyword(keyword_args) => keyword::handle(keyword_args, &base_url, &client).await,
        Commands::Event(event_args) => event::handle(event_args, &base_url, &client).await,
        Commands::SavedSearch(args) => saved_search::handle(args, &base_url, &client).await,
        Commands::Goal(args) => goal::handle(args, &base_url, &client).await,
        Commands::Config(args) => config::handle(args, &base_url, &client).await,
        #[cfg(feature = "language-tools")]
        Commands::LanguageTools(args) => {
            Box::pin(language_tools::handle(args, &base_url, &client)).await
        }
        Commands::Deploy(deploy_args) => deploy::handle(deploy_args, &local_env()?).await,
        Commands::Vcs(vcs_args) => notes_vcs::handle(vcs_args, &base_url, &client).await,
        Commands::Host(_) | Commands::Login(_) | Commands::Logout(_) => {
            unreachable!("handled above")
        }
        Commands::Sync(sync_args) => {
            sync_notes(&base_url, &client, sync_args)
                .await
                .map_err(|e| miette!("{}", e))?;
            Ok(())
        }
        Commands::Migrate(migrate::MigrateArgs {
            adapter: adapter_string,
            apkg: Some(apkg_path),
            no_history,
            tag,
            dry_run,
        }) => {
            if adapter_string != "anki" {
                return Err(miette!(
                    "`--apkg` is only supported with `--adapter anki`, not `{adapter_string}`"
                ));
            }
            migrate::import_apkg_file(
                &base_url,
                &client,
                &apkg_path,
                !no_history,
                tag.as_deref(),
                dry_run,
            )
            .await
            .map_err(|e| miette!("{e}"))?;
            Ok(())
        }
        Commands::Migrate(migrate::MigrateArgs {
            adapter: adapter_string,
            apkg: None,
            dry_run,
            ..
        }) => {
            let mut adapter =
                get_adapter_from_string(adapter_string.as_str()).map_err(|e| miette!("{:?}", e))?;
            let env_config = local_env()?;
            let connect_options = SqliteConnectOptions::from_str(env_config.database_url.as_str())
                .map_err(|e| miette!("{:?}", e))?
                .with_regexp();
            let pool = SqlitePoolOptions::new()
                .max_lifetime(None)
                .idle_timeout(None)
                .connect_with(connect_options)
                .await
                .map_err(|e| miette!("Failed to connect to the database: {:?}", e))?;
            migrate::migrate_from_adapter(&base_url, &pool, &client, adapter.as_mut(), dry_run)
                .await
                .map_err(|e| miette!("{}", e))?;
            Ok(())
        }
        Commands::Import(import::ImportArgs {
            table: Some(import::ImportTableCommand::Csv(args)),
            ..
        }) => import::import_table(args, &base_url, &client).await,
        Commands::Import(import::ImportArgs {
            table: None,
            adapter: adapter_string,
            parser: parser_string_opt,
            to_parser: to_parser_string_opt,
            files,
            dry_run,
            strip_liveness,
        }) => {
            // Route `.apkg` files directly to Anki package import.
            if !files.is_empty()
                && files.iter().all(|f| {
                    f.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("apkg"))
                })
            {
                for path in &files {
                    migrate::import_apkg_file(&base_url, &client, path, true, None, dry_run)
                        .await
                        .map_err(|e| miette!("{e}"))?;
                }
                return Ok(());
            }
            let parser = parser_string_opt
                .map(|parser_string| find_parser(parser_string.as_str(), &get_all_parsers()))
                .transpose()
                .map_err(|e| miette!("{:?}", e))?;
            let mut adapter =
                get_adapter_from_string(adapter_string.as_str()).map_err(|e| miette!("{:?}", e))?;
            let to_parser_opt = to_parser_string_opt
                .map(|to_parser_string| find_parser(to_parser_string.as_str(), &get_all_parsers()))
                .transpose()
                .map_err(|e| miette!("{:?}", e))?;

            // Into spares, the images, audio and image occlusions of shared files go to the host
            let media_uploader = (adapter_string == "spares").then_some(import::MediaUploader {
                base_url: &base_url,
                client: &client,
            });
            let unpack_dir = std::env::temp_dir().join(format!(
                "spares-import-{}-{}",
                std::process::id(),
                chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
            ));
            let imported = async {
                let files = import::unpack_bundles(&files, &unpack_dir)?;
                import::import_files(
                    adapter.as_mut(),
                    parser.as_deref(),
                    to_parser_opt.as_deref(),
                    files.as_slice(),
                    dry_run,
                    false,
                    strip_liveness,
                    media_uploader.as_ref(),
                )
                .await
            }
            .await;
            let _ = std::fs::remove_dir_all(&unpack_dir);
            imported.into_diagnostic().map_err(|e| miette!("{:?}", e))?;
            Ok(())
        }
    }
}
