//! Anki's profiles on this machine, each a collection in Anki's data directory, packed as the
//! `.colpkg` Anki would export, so moving to spares needs no export by hand.

use std::io::Cursor;
use std::io::Write as _;
use std::path::Path;
use std::path::PathBuf;

use serde_json::Map;
use serde_json::Value;
use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

const COLLECTION: &str = "collection.anki2";

/// The most a package may hold: what the server takes (`APKG_BODY_LIMIT` in `spares_server`)
const MAX_PACKAGE_SIZE: u64 = 1024 * 1024 * 1024;

/// A profile: its name, and its directory in Anki's
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub dir: PathBuf,
}

/// The directory Anki keeps its profiles in: `ANKI_BASE`, as Anki reads it, or the first of its
/// usual places that exists
pub fn base_dir() -> Option<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    if let Some(base) = set("ANKI_BASE") {
        return Some(PathBuf::from(base));
    }
    let home = set("HOME").map(PathBuf::from);
    let in_home = |path: &str| home.as_ref().map(|home| home.join(path));
    let candidates = if cfg!(target_os = "macos") {
        vec![in_home("Library/Application Support/Anki2")]
    } else if cfg!(windows) {
        vec![set("APPDATA").map(|dir| PathBuf::from(dir).join("Anki2"))]
    } else {
        vec![
            set("XDG_DATA_HOME").map(|dir| PathBuf::from(dir).join("Anki2")),
            in_home(".local/share/Anki2"),
            // Flatpak's
            in_home(".var/app/net.ankiweb.Anki/data/Anki2"),
        ]
    };
    let mut candidates = candidates.into_iter().flatten().peekable();
    let first = candidates.peek().cloned();
    candidates.find(|dir| dir.is_dir()).or(first)
}

/// The profiles in `base`, by name
fn profiles(base: &Path) -> Result<Vec<Profile>, String> {
    let entries = std::fs::read_dir(base)
        .map_err(|e| format!("Failed to read Anki's directory {}: {e}", base.display()))?;
    let mut profiles: Vec<Profile> = entries
        .flatten()
        .filter(|entry| entry.path().join(COLLECTION).is_file())
        .map(|entry| Profile {
            name: entry.file_name().to_string_lossy().into_owned(),
            dir: entry.path(),
        })
        .collect();
    profiles.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(profiles)
}

/// The profile called `name` in `base`, or its only one if `name` is empty
pub fn find(base: &Path, name: &str) -> Result<Profile, String> {
    let mut profiles = profiles(base)?;
    if profiles.is_empty() {
        return Err(format!(
            "Anki has no profile with a collection in {} (set ANKI_BASE if Anki's data is \
             elsewhere)",
            base.display()
        ));
    }
    let names = profiles
        .iter()
        .map(|profile| format!("\"{}\"", profile.name))
        .collect::<Vec<_>>()
        .join(", ");
    if name.is_empty() {
        return if profiles.len() == 1 {
            Ok(profiles.remove(0))
        } else {
            Err(format!(
                "Anki has several profiles: name one of {names} with --profile"
            ))
        };
    }
    profiles
        .into_iter()
        .find(|profile| profile.name == name)
        .ok_or_else(|| format!("Anki has no profile \"{name}\", only {names}"))
}

/// `profile` as a package of its whole collection, for
/// [`import_apkg`](super::apkg::import_apkg). Only reads the profile. Fails while Anki has it open,
/// as its latest changes are then not in the file yet.
pub fn package(profile: &Profile) -> Result<Vec<u8>, String> {
    let write_ahead_log = profile.dir.join(format!("{COLLECTION}-wal"));
    if std::fs::metadata(&write_ahead_log).is_ok_and(|log| log.len() > 0) {
        return Err(format!(
            "Anki has the profile \"{}\" open: close Anki, and run this again",
            profile.name
        ));
    }
    let read = |path: &Path| {
        std::fs::read(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))
    };
    let collection = profile.dir.join(COLLECTION);
    let mut media: Vec<(String, PathBuf)> = Vec::new();
    let mut size = std::fs::metadata(&collection).map_or(0, |file| file.len());
    // A collection without media may have no directory for them
    if let Ok(entries) = std::fs::read_dir(profile.dir.join("collection.media")) {
        for entry in entries.flatten() {
            if let Ok(file) = std::fs::metadata(entry.path())
                && file.is_file()
                && let Ok(name) = entry.file_name().into_string()
            {
                size += file.len();
                media.push((name, entry.path()));
            }
        }
    }
    if size > MAX_PACKAGE_SIZE {
        return Err(format!(
            "The collection and its media are {} MB, more than the {} MB that can be imported at \
             once. In Anki, export a deck at a time with its media, and import each with \
             `spares migrate --apkg`",
            size / (1024 * 1024),
            MAX_PACKAGE_SIZE / (1024 * 1024)
        ));
    }
    media.sort();

    let failed = |e: &dyn std::fmt::Display| format!("Failed to pack Anki's collection: {e}");
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    // Media are compressed already
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    // Read by its tables, whatever its version, so under the name of an uncompressed collection
    zip.start_file("collection.anki21", deflated)
        .map_err(|e| failed(&e))?;
    zip.write_all(&read(&collection)?).map_err(|e| failed(&e))?;
    let mut index = Map::new();
    for (i, (name, path)) in media.into_iter().enumerate() {
        zip.start_file(i.to_string(), stored)
            .map_err(|e| failed(&e))?;
        zip.write_all(&read(&path)?).map_err(|e| failed(&e))?;
        index.insert(i.to_string(), Value::String(name));
    }
    zip.start_file("media", deflated).map_err(|e| failed(&e))?;
    zip.write_all(Value::Object(index).to_string().as_bytes())
        .map_err(|e| failed(&e))?;
    Ok(zip.finish().map_err(|e| failed(&e))?.into_inner())
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;

    use chrono::Utc;
    use sqlx::SqlitePool;

    use super::super::apkg::ImportApkgOptions;
    use super::super::apkg::import_apkg;
    use super::*;

    /// A profile as Anki leaves it on disk, from its export of the fixtures' collection
    fn profile(base: &Path, name: &str) -> PathBuf {
        let exported = include_bytes!("../../../../tests/fixtures/anki/settings_legacy.colpkg");
        let mut zip = zip::ZipArchive::new(Cursor::new(&exported[..])).unwrap();
        let mut collection = Vec::new();
        zip.by_name("collection.anki21")
            .unwrap()
            .read_to_end(&mut collection)
            .unwrap();
        let dir = base.join(name);
        std::fs::create_dir_all(dir.join("collection.media")).unwrap();
        std::fs::write(dir.join(COLLECTION), collection).unwrap();
        std::fs::write(dir.join("collection.media/a ü.png"), b"image").unwrap();
        dir
    }

    #[test]
    fn profiles_are_found_by_name() {
        let base = tempfile::tempdir().unwrap();
        assert!(find(base.path(), "").unwrap_err().contains("no profile"));
        profile(base.path(), "User 1");
        // Not a profile
        std::fs::create_dir(base.path().join("addons21")).unwrap();
        assert_eq!(find(base.path(), "").unwrap().name, "User 1");
        profile(base.path(), "Work");
        let error = find(base.path(), "").unwrap_err();
        assert!(error.contains("\"User 1\", \"Work\""), "{error}");
        assert_eq!(find(base.path(), "Work").unwrap().name, "Work");
        assert!(find(base.path(), "Home").is_err());
        assert!(find(&base.path().join("missing"), "").is_err());
    }

    #[sqlx::test]
    async fn a_profile_imports_like_its_export(_pool: SqlitePool) {
        let base = tempfile::tempdir().unwrap();
        let dir = profile(base.path(), "User 1");
        let before = std::fs::read(dir.join(COLLECTION)).unwrap();
        let bytes = package(&find(base.path(), "").unwrap()).unwrap();
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        crate::collection::migrate(&pool).await.unwrap();
        let options = ImportApkgOptions {
            collection: true,
            ..ImportApkgOptions::default()
        };
        let response = import_apkg(&pool, &bytes, &options, Utc::now())
            .await
            .unwrap();
        assert_eq!(response.note_count, 7, "{response:?}");
        assert!(
            response
                .settings_set
                .contains(&"day_starts_at = 5".to_string()),
            "{response:?}"
        );
        assert_eq!(std::fs::read(dir.join(COLLECTION)).unwrap(), before);

        // Anki has it open
        std::fs::write(dir.join("collection.anki2-wal"), b"changes").unwrap();
        let error = package(&find(base.path(), "").unwrap()).unwrap_err();
        assert!(error.contains("close Anki"), "{error}");
    }
}
