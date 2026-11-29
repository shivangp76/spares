//! Two hosts, one the other's upstream: the laptop's copy of a collection syncing with the root, as
//! one of its user's devices (see `spares_core::sync::devices` and `spares_server::handlers::relay`).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

use spares_core::collection::Collection;
use spares_core::config::Replica;
use spares_core::model::NoteId;
use spares_core::parsers::get_all_parsers;
use spares_core::schema::note::CreateNoteRequest;
use spares_core::schema::note::CreateNotesRequest;
use spares_core::schema::parser::CreateParserRequest;
use spares_core::sync::devices::EnrollRequest;
use spares_core::sync::http::HttpRemote;
use spares_core::sync::http::RemoteAuth;
use spares_core::sync::run::SyncMode;
use spares_server::AppState;
use spares_server::host::Host;
use spares_server::host::accounts::NewUser;
use spares_server::host::auth::Scope;
use spares_server::route::create_router;

struct TestHost {
    host: Arc<Host>,
    url: String,
    root: PathBuf,
}

impl Drop for TestHost {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A host on a port of its own, with the account `me`, in a root of its own: numbered, since the
/// clock can't tell apart two tests that start together (macOS's has microsecond resolution).
async fn host(name: &str) -> TestHost {
    static HOSTS: AtomicUsize = AtomicUsize::new(0);
    let root = std::env::temp_dir().join(format!(
        "spares-two-hosts-{name}-{}-{}",
        std::process::id(),
        HOSTS.fetch_add(1, Ordering::Relaxed)
    ));
    // What a run that panicked under the same process id left
    let _ = std::fs::remove_dir_all(&root);
    let host = Host::create(&root, "127.0.0.1:0").await.unwrap();
    host.create_user(NewUser {
        id: Some("me"),
        name: "me",
        email: None,
        password: "password1",
        admin: true,
        email_verified: true,
    })
    .await
    .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let router = create_router(
        Arc::new(AppState {
            host: Arc::clone(&host),
        }),
        None,
    );
    tokio::spawn(async move { axum::serve(listener, router).await });
    TestHost { host, url, root }
}

async fn note_texts(collection: &Collection) -> Vec<String> {
    sqlx::query_scalar("SELECT data FROM note ORDER BY id")
        .fetch_all(&collection.db)
        .await
        .unwrap()
}

async fn create(collection: &Arc<Collection>, parser_id: i64, data: &str) -> NoteId {
    let created = collection
        .scope(spares_core::api::note::create_notes(
            &collection.db,
            CreateNotesRequest {
                parser_id,
                requests: vec![CreateNoteRequest {
                    data: data.to_string(),
                    keywords: Vec::new(),
                    tags: Vec::new(),
                    is_suspended: false,
                    custom_data: serde_json::Map::new(),
                }],
            },
            chrono::Utc::now(),
            &get_all_parsers(),
            false,
        ))
        .await
        .unwrap();
    created.notes[0].id
}

async fn sync(collection: &Arc<Collection>, mode: SyncMode) {
    let temp = collection.paths.cache.join("sync");
    std::fs::create_dir_all(&temp).unwrap();
    collection
        .scope(spares_core::sync::files::sync_now(
            &collection.db,
            mode,
            &temp,
        ))
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::too_many_lines, reason = "one scenario")]
async fn a_laptop_syncs_with_its_upstream_as_a_device() {
    let root = host("root").await;
    let laptop = host("laptop").await;

    // The laptop's collection, with a note, before it has an upstream: the root of its own chain
    let collection = laptop.host.collection("me").await.unwrap();
    assert_eq!(collection.replica(), Some(Replica::ROOT));
    let parser = collection
        .scope(spares_core::api::parser::create_parser(
            &collection.db,
            CreateParserRequest {
                name: "markdown".to_string(),
                config: None,
            },
            false,
        ))
        .await
        .unwrap();
    create(&collection, parser.id, "On the laptop: {{Paris}}").await;

    // `spares sync login`: a sync token at the root, and a replica from it
    let (_, token) = spares_server::host::auth::create_token(
        &root.host.accounts,
        "me",
        "laptop (host)",
        Scope::Sync,
    )
    .await
    .unwrap();
    let remote = HttpRemote::new(&root.url, RemoteAuth::Token(token.clone())).unwrap();
    let enrolled = remote
        .enroll_with(&EnrollRequest {
            name: "laptop (host)".to_string(),
            host: true,
            replica: None,
        })
        .await
        .unwrap();
    assert_eq!(enrolled.replica, 0, "a host gets the laptop's number");
    let devices = spares_server::host::auth::devices(&root.host.accounts, "me")
        .await
        .unwrap();
    assert_eq!(devices[0].replica, Some(0), "recorded on its token");
    let config = collection.paths.config_file();
    let contents = std::fs::read_to_string(&config).unwrap_or_default();
    let contents = spares_core::config::set_sync_values(
        &contents,
        [
            ("url", root.url.clone().into()),
            ("token", token.clone().into()),
            ("replica", 0_i64.into()),
        ],
    )
    .unwrap();
    std::fs::write(&config, contents).unwrap();
    collection.set_replica(Some(Replica::LAPTOP));

    // The first sync is a full one; then changes go both ways.
    sync(&collection, SyncMode::FullUpload).await;
    let upstream = root.host.collection("me").await.unwrap();
    assert_eq!(
        note_texts(&upstream).await,
        ["On the laptop: {{[o:1]Paris}}"]
    );
    create(&upstream, parser.id, "On the root: {{Rome}}").await;
    create(&collection, parser.id, "Laptop again: {{Lyon}}").await;
    sync(&collection, SyncMode::Normal).await;
    let mut laptop_notes = note_texts(&collection).await;
    let mut root_notes = note_texts(&upstream).await;
    laptop_notes.sort();
    root_notes.sort();
    assert_eq!(laptop_notes.len(), 3, "{laptop_notes:?}");
    assert_eq!(laptop_notes, root_notes);

    // A browser on the laptop enrolls with the root through it.
    let (_, cli_token) =
        spares_server::host::auth::create_token(&laptop.host.accounts, "me", "CLI", Scope::All)
            .await
            .unwrap();
    let through_laptop = HttpRemote::new(&laptop.url, RemoteAuth::Token(cli_token)).unwrap();
    let browser = through_laptop.enroll("phone").await.unwrap();
    assert_eq!(browser.replica, 2);
    let at_root: Vec<i64> = sqlx::query_scalar("SELECT replica FROM sync_device ORDER BY replica")
        .fetch_all(&upstream.db)
        .await
        .unwrap();
    assert_eq!(at_root, [0, 2]);
    let at_laptop: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sync_device")
        .fetch_one(&collection.db)
        .await
        .unwrap();
    assert_eq!(at_laptop, 0, "the laptop gives out no numbers");
    let devices = through_laptop.devices().await.unwrap();
    assert_eq!(devices.len(), 2);
    through_laptop.unenroll(2).await.unwrap();

    // Another user on the root can't reach this collection with their own token.
    root.host
        .create_user(NewUser {
            id: Some("other"),
            name: "other",
            email: None,
            password: "password2",
            admin: false,
            email_verified: false,
        })
        .await
        .unwrap();
    let (_, other_token) =
        spares_server::host::auth::create_token(&root.host.accounts, "other", "x", Scope::Sync)
            .await
            .unwrap();
    let other = HttpRemote::new(&root.url, RemoteAuth::Token(other_token)).unwrap();
    let err = spares_core::sync::run::SyncRemote::meta(&other, 0)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("not enrolled"), "{err}");

    drop((collection, upstream));
    laptop.host.close_all().await;
    root.host.close_all().await;
}

/// The laptop's collection, synced with `root` as its upstream once, and the root's copy.
async fn laptop_with_upstream(
    root: &TestHost,
    laptop: &TestHost,
) -> (Arc<Collection>, Arc<Collection>) {
    let collection = laptop.host.collection("me").await.unwrap();
    let (_, token) = spares_server::host::auth::create_token(
        &root.host.accounts,
        "me",
        "laptop (host)",
        Scope::Sync,
    )
    .await
    .unwrap();
    HttpRemote::new(&root.url, RemoteAuth::Token(token.clone()))
        .unwrap()
        .enroll_with(&EnrollRequest {
            name: "laptop (host)".to_string(),
            host: true,
            replica: None,
        })
        .await
        .unwrap();
    let config = collection.paths.config_file();
    let contents = std::fs::read_to_string(&config).unwrap_or_default();
    let contents = spares_core::config::set_sync_values(
        &contents,
        [
            ("url", root.url.clone().into()),
            ("token", token.into()),
            ("replica", 0_i64.into()),
        ],
    )
    .unwrap();
    std::fs::write(&config, contents).unwrap();
    collection.set_replica(Some(Replica::LAPTOP));
    sync(&collection, SyncMode::FullUpload).await;
    let upstream = root.host.collection("me").await.unwrap();
    (collection, upstream)
}

/// The directory of `collection`'s image occlusion files
async fn image_occlusion_dir(collection: &Arc<Collection>) -> PathBuf {
    collection
        .scope(async { spares_core::sync::media::MediaKind::ImageOcclusion.directory() })
        .await
}

/// Writes `contents` to `path`, changed `seconds_ago` seconds ago (negative for later)
fn write_at(path: &std::path::Path, contents: &[u8], seconds_ago: i64) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
    let now = std::time::SystemTime::now();
    let delta = std::time::Duration::from_secs(seconds_ago.unsigned_abs());
    let at = if seconds_ago >= 0 {
        now - delta
    } else {
        now + delta
    };
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(at)
        .unwrap();
}

/// An image occlusion's files change under one name, so a sync compares them by hash: a file
/// replaced on either side replaces the other side's, the newer one winning.
#[tokio::test(flavor = "multi_thread")]
async fn a_replaced_image_occlusion_file_reaches_the_other_side() {
    let root = host("root").await;
    let laptop = host("laptop").await;
    let (collection, upstream) = laptop_with_upstream(&root, &laptop).await;
    let (laptop_dir, root_dir) = (
        image_occlusion_dir(&collection).await,
        image_occlusion_dir(&upstream).await,
    );
    let svg = |width: u32| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg"><g class="layer" id="clozes-group"><rect id="a" x="1" y="1" width="{width}" height="2"/></g></svg>"#
        )
    };
    let (image, clozes) = ("roster-0123456789ab.png", "roster-0123456789ab_clozes.svg");
    write_at(&laptop_dir.join(image), b"first image", 60);
    write_at(&laptop_dir.join(clozes), svg(2).as_bytes(), 60);
    sync(&collection, SyncMode::Normal).await;
    assert_eq!(std::fs::read(root_dir.join(image)).unwrap(), b"first image");

    // Replaced on the laptop, at the same path: before, the root kept the first image for good.
    write_at(&laptop_dir.join(image), b"second image", -5);
    sync(&collection, SyncMode::Normal).await;
    assert_eq!(
        std::fs::read(root_dir.join(image)).unwrap(),
        b"second image"
    );

    // Rewritten on the root, as parsing a note edited there writes card orders into it
    write_at(&root_dir.join(clozes), svg(3).as_bytes(), -30);
    sync(&collection, SyncMode::Normal).await;
    assert_eq!(
        std::fs::read_to_string(laptop_dir.join(clozes)).unwrap(),
        svg(3)
    );
    assert_eq!(
        std::fs::read(laptop_dir.join(image)).unwrap(),
        b"second image",
        "the laptop's newer image is kept"
    );

    // Once both sides have the same files, a sync sends and receives none.
    let listed = |dir: PathBuf| {
        let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| {
                (
                    e.file_name().into_string().unwrap(),
                    std::fs::read(e.path()).unwrap(),
                )
            })
            .filter(|(name, _)| !name.starts_with('.'))
            .collect();
        files.sort();
        files
    };
    assert_eq!(listed(laptop_dir.clone()), listed(root_dir.clone()));
    let remote = collection
        .scope(async {
            let upstream = spares_core::config::read_external_config().unwrap().sync;
            HttpRemote::new(&upstream.url.unwrap(), RemoteAuth::token(upstream.token)).unwrap()
        })
        .await;
    let sent = collection
        .scope(spares_core::sync::files::send_media(&remote))
        .await
        .unwrap();
    let received = collection
        .scope(spares_core::sync::files::receive_media(&remote))
        .await
        .unwrap();
    assert_eq!((sent, received.received), (0, 0));

    drop((collection, upstream));
    laptop.host.close_all().await;
    root.host.close_all().await;
}

/// A root whose `[sync] url` is its own address, as a copied config.toml can make it, fails its own
/// sync and its devices' at once, instead of relaying to itself until it runs out of open files.
#[tokio::test(flavor = "multi_thread")]
async fn a_host_whose_upstream_is_itself_refuses_the_loop() {
    let root = host("loop").await;
    let collection = root.host.collection("me").await.unwrap();
    let (_, token) =
        spares_server::host::auth::create_token(&root.host.accounts, "me", "itself", Scope::Sync)
            .await
            .unwrap();
    let config = collection.paths.config_file();
    let contents = std::fs::read_to_string(&config).unwrap_or_default();
    let contents = spares_core::config::set_sync_values(
        &contents,
        [("url", root.url.clone().into()), ("token", token.into())],
    )
    .unwrap();
    std::fs::write(&config, contents).unwrap();

    let within = std::time::Duration::from_secs(30);
    // Its own sync
    let temp = collection.paths.cache.join("sync");
    std::fs::create_dir_all(&temp).unwrap();
    let err = tokio::time::timeout(
        within,
        collection.scope(spares_core::sync::files::sync_now(
            &collection.db,
            SyncMode::Normal,
            &temp,
        )),
    )
    .await
    .expect("refused at once")
    .unwrap_err();
    assert!(err.to_string().contains("leads back to this host"), "{err}");

    // A device's request, which the host relays to its upstream: itself
    let (_, cli_token) =
        spares_server::host::auth::create_token(&root.host.accounts, "me", "CLI", Scope::All)
            .await
            .unwrap();
    let device = HttpRemote::new(&root.url, RemoteAuth::Token(cli_token)).unwrap();
    let err = tokio::time::timeout(within, device.enroll("phone"))
        .await
        .expect("refused at once")
        .unwrap_err();
    assert!(err.to_string().contains("leads back to this host"), "{err}");

    drop(collection);
    root.host.close_all().await;
}

#[tokio::test]
async fn invalid_sync_settings_keep_the_last_success_visible() {
    let host = host("invalid-settings").await;
    let collection = host.host.collection("me").await.unwrap();
    sqlx::query("INSERT OR REPLACE INTO app_state (key, value) VALUES ('last_sync_at', '42')")
        .execute(&collection.db)
        .await
        .unwrap();
    let path = host.host.paths("me").config_file();
    // A collection without settings of its own has no config.toml
    let saved = std::fs::read(&path).unwrap_or_default();
    std::fs::write(&path, "day_starts_at = 50\n").unwrap();
    let error = spares_server::auto_sync::syncs_automatically(&host.host.paths("me")).unwrap_err();
    assert!(error.to_string().contains("day_starts_at"));
    host.host.sync.start(Arc::clone(&collection)).await;
    let (_, token) = spares_server::host::auth::create_token(
        &host.host.accounts,
        "me",
        "sync status",
        Scope::All,
    )
    .await
    .unwrap();
    let status = async || {
        reqwest::Client::new()
            .get(format!("{}/api/sync/status", host.url))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json::<serde_json::Value>()
            .await
            .unwrap()
    };
    let failed = status().await;
    assert!(
        failed["auto_sync_error"]
            .as_str()
            .unwrap()
            .contains("day_starts_at")
    );
    assert_eq!(failed["last_sync_at"], 42);
    // A fresh request cannot open the collection at all while the invalid file is on disk.
    host.host.close("me").await;
    let unavailable = status().await;
    assert_eq!(unavailable["last_sync_at"], 42);
    assert!(
        unavailable["auto_sync_error"]
            .as_str()
            .unwrap()
            .contains("day_starts_at")
    );
    std::fs::write(path, saved).unwrap();
    host.host
        .sync
        .start(host.host.collection("me").await.unwrap())
        .await;
    assert!(status().await["auto_sync_error"].is_null());
}

/// The `app_state` value at `key` of `collection`
async fn app_state(collection: &Collection, key: &str) -> Option<String> {
    sqlx::query_scalar("SELECT value FROM app_state WHERE key = ?")
        .bind(key)
        .fetch_optional(&collection.db)
        .await
        .unwrap()
}

/// The laptop's web app sees the root's optimize state: its proposal, which it discards there,
/// and a dismissal, which it records there too. The laptop's token at the root is a `sync` one.
#[tokio::test(flavor = "multi_thread")]
async fn a_host_with_an_upstream_shows_and_changes_the_roots_optimize_state() {
    let root = host("optimize-root").await;
    let laptop = host("optimize-laptop").await;
    let (collection, upstream) = Box::pin(laptop_with_upstream(&root, &laptop)).await;

    let evaluation = spares_core::schema::review::ParametersEvaluation {
        log_loss: 0.5,
        rmse_bins: 0.1,
    };
    let proposal = spares_core::schema::review::OptimizeProposal {
        parameters: vec![1.0; 34],
        current_parameters: Vec::new(),
        current: evaluation,
        optimized: spares_core::schema::review::ParametersEvaluation {
            log_loss: 0.4,
            ..evaluation
        },
        review_count: 600,
        card_count: 100,
        fitted_at: chrono::NaiveDate::from_ymd_opt(2026, 11, 28).unwrap(),
    };
    sqlx::query("INSERT INTO app_state (key, value) VALUES ('fsrs_parameters_proposal', ?)")
        .bind(serde_json::to_string(&proposal).unwrap())
        .execute(&upstream.db)
        .await
        .unwrap();

    let (_, token) =
        spares_server::host::auth::create_token(&laptop.host.accounts, "me", "CLI", Scope::All)
            .await
            .unwrap();
    let client = reqwest::Client::new();
    let api = |method: reqwest::Method, path: &str| {
        client
            .request(
                method,
                format!("{}/api/scheduler/fsrs/optimize/{path}", laptop.url),
            )
            .bearer_auth(&token)
    };

    let status: serde_json::Value = api(reqwest::Method::GET, "status")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(status["proposal"]["review_count"], 600, "{status}");
    assert_eq!(status["suggested"], false, "{status}");

    let answer = api(reqwest::Method::POST, "dismiss")
        .json(&serde_json::json!({}))
        .send()
        .await
        .unwrap();
    assert!(
        answer.status().is_success(),
        "{}",
        answer.text().await.unwrap()
    );
    for side in [&collection, &upstream] {
        assert!(
            app_state(side, "fsrs_optimize_dismissed").await.is_some(),
            "dismissed on both"
        );
    }

    let answer = api(reqwest::Method::DELETE, "proposal")
        .send()
        .await
        .unwrap();
    assert!(
        answer.status().is_success(),
        "{}",
        answer.text().await.unwrap()
    );
    assert_eq!(app_state(&upstream, "fsrs_parameters_proposal").await, None);
    let status: serde_json::Value = api(reqwest::Method::GET, "status")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(status["proposal"], serde_json::Value::Null, "{status}");

    drop((collection, upstream));
    laptop.host.close_all().await;
    root.host.close_all().await;
}
