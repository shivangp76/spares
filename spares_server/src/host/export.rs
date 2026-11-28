//! Moving a collection between hosts, and backing a host up.
//!
//! - **Export** ([`export`]): a `.tar.gz` of the user's directory, with a consistent copy of the
//!   database. What spares recreates is in the user's cache, outside it (see
//!   [`super::cache_root`]), so it isn't exported: the importing host renders again. A user downloads their own
//!   (`GET /api/account/export`); the admin runs `spares host export`.
//! - **Import** ([`import_archive`]): another host's export, into an account whose collection is
//!   empty (`spares host import <archive> <user>`). A user's directory has the same shape on every
//!   host, so this is unpacking it.
//! - **Backups** ([`backup`]): an export of every user's directory, and a copy of
//!   `accounts.sqlite`, into a directory (`spares host backup`), which works while the host runs.
//!   For continuous backups, point Litestream at each `collection.sqlite` and `accounts.sqlite`
//!   instead, and snapshot the rest of the directories.

use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

use spares_core::Error;

use super::CollectionPaths;
use super::Host;
use super::accounts::invalid;
use super::accounts::random_string;

fn io(path: &Path, source: std::io::Error) -> Error {
    Error::Io {
        description: path.display().to_string(),
        source,
    }
}

fn run_tar(command: &mut Command) -> Result<(), Error> {
    let output = command.output().map_err(|e| Error::Io {
        description: "Failed to run tar".to_string(),
        source: e,
    })?;
    if output.status.success() {
        Ok(())
    } else {
        Err(invalid(format!(
            "tar failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )))
    }
}

/// A consistent copy of a SQLite database that may be in use.
pub async fn snapshot(database: &Path, to: &Path) -> Result<(), Error> {
    use std::str::FromStr;
    let _ = std::fs::remove_file(to);
    let options =
        sqlx::sqlite::SqliteConnectOptions::from_str(&format!("sqlite://{}", database.display()))
            .map_err(super::accounts::sqlx_error)?
            .read_only(true);
    let db = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .map_err(super::accounts::sqlx_error)?;
    sqlx::query("VACUUM INTO ?")
        .bind(to.to_string_lossy())
        .execute(&db)
        .await
        .map_err(super::accounts::sqlx_error)?;
    db.close().await;
    Ok(())
}

/// Current collection export archive format version written to `export.json`.
pub const EXPORT_FORMAT_VERSION: u32 = 1;
const EXPORT_MANIFEST_FILE_NAME: &str = "export.json";

#[derive(serde::Deserialize)]
struct ExportManifest {
    format_version: u32,
}

fn validate_export_manifest(archive: &Path, member: &str) -> Result<(), Error> {
    let output = Command::new("tar")
        .arg("-xOzf")
        .arg(archive)
        .arg(member)
        .output()
        .map_err(|e| io(archive, e))?;
    if !output.status.success() {
        return Err(invalid(format!(
            "Failed to read {EXPORT_MANIFEST_FILE_NAME} from {}",
            archive.display()
        )));
    }
    let manifest: ExportManifest = serde_json::from_slice(&output.stdout).map_err(|e| {
        invalid(format!(
            "{} has an invalid {EXPORT_MANIFEST_FILE_NAME}: {e}",
            archive.display()
        ))
    })?;
    if manifest.format_version == 0 || manifest.format_version > EXPORT_FORMAT_VERSION {
        return Err(invalid(format!(
            "{} uses export format version {}, which this version of spares does not support \
             (supported: 1..={EXPORT_FORMAT_VERSION}). Update spares before importing it.",
            archive.display(),
            manifest.format_version
        )));
    }
    Ok(())
}

/// Writes user `id`'s directory to `out`, a `.tar.gz`.
pub async fn export(host: &Host, id: &str, out: &Path) -> Result<(), Error> {
    let paths = host.paths(id);
    if !paths.database().is_file() {
        return Err(invalid(format!("{id} has no collection")));
    }
    let staging = host.root.join(format!(".export-{}", random_string(10)));
    std::fs::create_dir_all(&staging).map_err(|e| io(&staging, e))?;
    let result = async {
        snapshot(
            &paths.database(),
            &staging.join(spares_core::collection::DATABASE_FILE_NAME),
        )
        .await?;
        // Strip host-specific `[sync]` credentials/replica from exported `config.toml`, exclude
        // host-specific git hooks, and include a versioned export manifest.
        let export_manifest = serde_json::json!({
            "format_version": EXPORT_FORMAT_VERSION,
            "spares_version": env!("CARGO_PKG_VERSION"),
        });
        std::fs::write(
            staging.join(EXPORT_MANIFEST_FILE_NAME),
            serde_json::to_string_pretty(&export_manifest).expect("manifest serializes"),
        )
        .map_err(|e| io(&staging.join(EXPORT_MANIFEST_FILE_NAME), e))?;

        let raw_config_path = paths.config.join("config.toml");
        let has_sanitized_config = if raw_config_path.is_file() {
            let text =
                std::fs::read_to_string(&raw_config_path).map_err(|e| io(&raw_config_path, e))?;
            let sanitized = match text.parse::<toml_edit::DocumentMut>() {
                Ok(mut doc) => {
                    doc.remove("sync");
                    doc.to_string()
                }
                Err(_) => text,
            };
            let staged_config = staging.join("config").join("config.toml");
            std::fs::create_dir_all(staged_config.parent().unwrap())
                .map_err(|e| io(&staged_config, e))?;
            std::fs::write(&staged_config, sanitized).map_err(|e| io(&staged_config, e))?;
            true
        } else {
            false
        };

        let staging_clone = staging.clone();
        let root_clone = paths.root.clone();
        let out_clone = out.to_path_buf();
        tokio::task::spawn_blocking(move || -> Result<(), Error> {
            let tar = staging_clone.join("export.tar");
            run_tar(
                Command::new("tar")
                    .arg("-cf")
                    .arg(&tar)
                    .args([
                        "--exclude",
                        "./collection.sqlite*",
                        "--exclude",
                        "./config/config.toml",
                        "--exclude",
                        "./notes.git/.git/hooks",
                        "--exclude",
                        "./render",
                        "--exclude",
                        "./cache",
                    ])
                    .arg("-C")
                    .arg(&root_clone)
                    .arg("."),
            )?;
            let mut append = Command::new("tar");
            append
                .arg("-rf")
                .arg(&tar)
                .arg("-C")
                .arg(&staging_clone)
                .arg(spares_core::collection::DATABASE_FILE_NAME)
                .arg("export.json");
            if has_sanitized_config {
                append.arg("config/config.toml");
            }
            run_tar(&mut append)?;
            let file = std::fs::File::create(&out_clone).map_err(|e| io(&out_clone, e))?;
            let status = Command::new("gzip")
                .arg("-c")
                .arg(&tar)
                .stdout(file)
                .status()
                .map_err(|e| io(&out_clone, e))?;
            if status.success() {
                Ok(())
            } else {
                Err(invalid(format!("gzip failed ({status})")))
            }
        })
        .await
        .map_err(|e| invalid(format!("export task failed: {e}")))?
    }
    .await;
    let _ = std::fs::remove_dir_all(&staging);
    result
}

/// The account's collection may only be the empty one it got when it was created, which the
/// import replaces.
pub(super) async fn ensure_empty_collection(
    host: &Host,
    user_id: &str,
    paths: &CollectionPaths,
) -> Result<(), Error> {
    if paths.database().exists() {
        let collection = host.collection(user_id).await?;
        let notes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM note")
            .fetch_one(&collection.db)
            .await
            .map_err(|e| Error::Sqlx { source: e })?;
        drop(collection);
        host.close(user_id).await;
        if notes > 0 {
            return Err(invalid(format!(
                "{} already has a collection with {notes} notes. Import into a new account.",
                paths.root.display()
            )));
        }
    }
    // Its database, notes repository and default config.toml go: the import's replace them. So
    // does what its cache has, which may be another collection's.
    for dir in [&paths.root, &paths.cache] {
        if dir.exists() {
            std::fs::remove_dir_all(dir).map_err(|e| io(dir, e))?;
        }
    }
    paths.create().map_err(|e| io(&paths.root, e))?;
    Ok(())
}

/// Unpacks an export into user `id`'s directory, whose collection must be empty, and opens the
/// collection, which checks and migrates it.
pub async fn import_archive(host: &Host, id: &str, archive: &Path) -> Result<(), Error> {
    let paths = host.paths(id);
    // Refused if a member would land outside the directory or is a symlink/hardlink/device node.
    let verbose = Command::new("tar")
        .arg("-tvzf")
        .arg(archive)
        .output()
        .map_err(|e| io(archive, e))?;
    let verbose_text = String::from_utf8_lossy(&verbose.stdout);
    if !verbose.status.success()
        || verbose_text.lines().any(|line| {
            let trimmed = line.trim_start();
            !trimmed.is_empty() && !trimmed.starts_with('-') && !trimmed.starts_with('d')
        })
    {
        return Err(invalid(format!(
            "{} contains unsupported archive entries (symlinks, links, or special files are not allowed)",
            archive.display()
        )));
    }
    let listing = Command::new("tar")
        .arg("-tzf")
        .arg(archive)
        .output()
        .map_err(|e| io(archive, e))?;
    let names = String::from_utf8_lossy(&listing.stdout);
    if !listing.status.success()
        || names.lines().any(|name| {
            let parts: Vec<&str> = name.split('/').collect();
            name.starts_with('/')
                || parts.contains(&"..")
                || parts.windows(2).any(|w| w == [".git", "hooks"])
        })
    {
        return Err(invalid(format!(
            "{} isn't an export of a collection",
            archive.display()
        )));
    }
    if !names
        .lines()
        .any(|name| name.trim_start_matches("./") == spares_core::collection::DATABASE_FILE_NAME)
    {
        return Err(invalid(format!(
            "{} has no {}",
            archive.display(),
            spares_core::collection::DATABASE_FILE_NAME
        )));
    }
    if let Some(manifest_member) = names
        .lines()
        .find(|name| name.trim_start_matches("./") == EXPORT_MANIFEST_FILE_NAME)
    {
        validate_export_manifest(archive, manifest_member)?;
    }
    ensure_empty_collection(host, id, &paths).await?;
    run_tar(
        Command::new("tar")
            .arg("-xzf")
            .arg(archive)
            .arg("-C")
            .arg(&paths.root),
    )?;
    let _ = std::fs::remove_file(paths.root.join(EXPORT_MANIFEST_FILE_NAME));
    if !paths.database().is_file() {
        return Err(invalid(format!(
            "{} has no {}",
            archive.display(),
            spares_core::collection::DATABASE_FILE_NAME
        )));
    }
    host.close(id).await;
    host.collection(id).await?;
    host.close(id).await;
    Ok(())
}

/// Exports every user's directory into `dir`, and copies `accounts.sqlite` there. Returns what it
/// wrote.
pub async fn backup(host: &Host, dir: &Path) -> Result<Vec<PathBuf>, Error> {
    std::fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
    let mut written = Vec::new();
    let accounts = dir.join(super::accounts::ACCOUNTS_FILE_NAME);
    snapshot(
        &host.root.join(super::accounts::ACCOUNTS_FILE_NAME),
        &accounts,
    )
    .await?;
    written.push(accounts);
    let host_toml = host.root.join(super::config::HOST_CONFIG_FILE_NAME);
    if host_toml.is_file() {
        let dest = dir.join(super::config::HOST_CONFIG_FILE_NAME);
        std::fs::copy(&host_toml, &dest).map_err(|e| io(&dest, e))?;
        written.push(dest);
    }
    for user in super::accounts::users(&host.accounts).await? {
        if !host.paths(&user.id).database().is_file() {
            continue;
        }
        let out = dir.join(format!("{}.tar.gz", user.id));
        export(host, &user.id, &out).await?;
        written.push(out);
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::accounts::NewUser;
    use crate::host::tests::test_host;

    /// An export moves a collection to another host's account.
    #[tokio::test]
    async fn an_export_moves_a_collection() {
        let (from, _from_root) = test_host().await;
        let collection = from.collection("me").await.unwrap();
        sqlx::query("INSERT INTO app_state (key, value) VALUES ('moved', 'yes')")
            .execute(&collection.db)
            .await
            .unwrap();
        std::fs::create_dir_all(collection.paths.media.join("images")).unwrap();
        std::fs::write(collection.paths.media.join("images/a.png"), "png").unwrap();
        std::fs::write(collection.paths.files.join("a.pdf"), "pdf").unwrap();
        std::fs::write(collection.paths.render.join("scratch"), "x").unwrap();
        drop(collection);
        let out = std::env::temp_dir().join(format!("spares-export-{}.tar.gz", random_string(6)));
        export(&from, "me", &out).await.unwrap();

        let (to, to_root) = test_host().await;
        to.create_user(NewUser {
            id: Some("newcomer"),
            name: "newcomer",
            email: None,
            password: "password1",
            admin: false,
            email_verified: false,
        })
        .await
        .unwrap();
        import_archive(&to, "newcomer", &out).await.unwrap();
        let moved = to.collection("newcomer").await.unwrap();
        let value: String = sqlx::query_scalar("SELECT value FROM app_state WHERE key = 'moved'")
            .fetch_one(&moved.db)
            .await
            .unwrap();
        assert_eq!(value, "yes");
        assert!(moved.paths.media.join("images/a.png").is_file());
        // `export.json` is validated and not left behind in the user's directory.
        assert!(!moved.paths.root.join(EXPORT_MANIFEST_FILE_NAME).exists());
        // Its cache isn't moved.
        assert!(!moved.paths.files.join("a.pdf").exists());
        assert!(!moved.paths.render.join("scratch").exists());
        // Not into a collection with notes, nor from an archive that isn't one
        assert!(
            import_archive(&to, "me", Path::new("/nonexistent.tar.gz"))
                .await
                .is_err()
        );

        let backups = to_root.0.join("backups");
        let written = backup(&to, &backups).await.unwrap();
        assert_eq!(written.len(), 4, "{written:?}");
        assert!(
            backups
                .join(crate::host::config::HOST_CONFIG_FILE_NAME)
                .is_file()
        );
        drop(moved);
        to.close_all().await;
        from.close_all().await;
        std::fs::remove_file(out).unwrap();
    }

    #[tokio::test]
    async fn import_archive_rejects_unsupported_format_version() {
        let (host, _root) = test_host().await;
        host.create_user(NewUser {
            id: Some("future"),
            name: "future",
            email: None,
            password: "password1",
            admin: false,
            email_verified: false,
        })
        .await
        .unwrap();
        let staging =
            std::env::temp_dir().join(format!("spares-future-export-{}", random_string(6)));
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::write(staging.join("collection.sqlite"), b"dummy").unwrap();
        std::fs::write(
            staging.join(EXPORT_MANIFEST_FILE_NAME),
            r#"{"format_version": 99, "spares_version": "9.0.0"}"#,
        )
        .unwrap();
        let archive = staging.join("future.tar.gz");
        run_tar(
            Command::new("tar")
                .arg("-czf")
                .arg(&archive)
                .arg("-C")
                .arg(&staging)
                .arg("collection.sqlite")
                .arg(EXPORT_MANIFEST_FILE_NAME),
        )
        .unwrap();

        let err = import_archive(&host, "future", &archive)
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("export format version 99"), "{err}");
        host.close_all().await;
        std::fs::remove_dir_all(&staging).unwrap();
    }
}
