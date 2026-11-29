//! Collection-relative portable media references inside note text.
//!
//! Instead of embedding host-specific absolute paths (such as
//! `/Users/me/Library/Application Support/spares/media/images/cell-0123456789ab.png`), notes can
//! reference files stored inside the collection's media directory with a portable prefix:
//!
//! - `spares-media/images/<filename>`
//! - `spares-media/audio/<filename>`
//! - `spares-media/image_occlusions/<filename>`
//!
//! Notes stored in SQLite and exported to the notes VCS keep these portable paths so a collection
//! can move across operating systems, user accounts, and hosts without breaking media links.
//! Rendering, audio playback, browser compilation, image occlusion parsing, and share-bundle
//! export resolve them to the local collection's media directories on demand. Existing absolute
//! paths remain supported for backwards compatibility.

use std::path::Path;
use std::path::PathBuf;

use crate::api::audio::get_audio_directory;
use crate::api::image::get_image_directory;
use crate::helpers::get_or_compile_regex;
use crate::parsers::image_occlusion::get_image_occlusion_directory;
use crate::sync::media::MediaKind;

/// Prefix of collection-relative portable media paths stored in note text.
pub const PORTABLE_MEDIA_PREFIX: &str = "spares-media/";

const IMAGES_SUBDIR: &str = "images";
const AUDIO_SUBDIR: &str = "audio";
const IMAGE_OCCLUSIONS_SUBDIR: &str = "image_occlusions";

/// Matches `spares-media/(images|audio|image_occlusions)/<filename>` when not embedded inside a
/// longer path or word.
const PORTABLE_MEDIA_REGEX: &str =
    r"(?<![\w./~-])spares-media/(images|audio|image_occlusions)/([^\s\x22'()\[\]{}<>\\,;|*?/]+)";

fn is_safe_media_filename(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains('\0')
        && name != "."
        && name != ".."
}

/// Constructs a portable media path (`spares-media/<subdir>/<filename>`) when `subdir` is a known
/// collection media subdirectory and `filename` is a single safe filename.
pub fn portable_media_path(subdir: &str, filename: &str) -> Option<PathBuf> {
    if !matches!(
        subdir,
        IMAGES_SUBDIR | AUDIO_SUBDIR | IMAGE_OCCLUSIONS_SUBDIR
    ) || !is_safe_media_filename(filename)
    {
        return None;
    }
    Some(PathBuf::from(format!(
        "{PORTABLE_MEDIA_PREFIX}{subdir}/{filename}"
    )))
}

/// Constructs the portable media path for a [`MediaKind`] and stored `filename`.
pub fn portable_media_path_for_kind(kind: MediaKind, filename: &str) -> Option<PathBuf> {
    let subdir = match kind {
        MediaKind::Image => IMAGES_SUBDIR,
        MediaKind::Audio => AUDIO_SUBDIR,
        MediaKind::ImageOcclusion => IMAGE_OCCLUSIONS_SUBDIR,
    };
    portable_media_path(subdir, filename)
}

#[cfg(not(target_family = "wasm"))]
fn same_dir(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    if let (Ok(ca), Ok(cb)) = (a.canonicalize(), b.canonicalize()) {
        return ca == cb;
    }
    false
}

#[cfg(target_family = "wasm")]
fn same_dir(a: &Path, b: &Path) -> bool {
    a == b
}

/// Converts a file path inside the collection's `images`, `audio`, or `image_occlusions`
/// directory into its portable `spares-media/<subdir>/<filename>` form. Returns `Some` unchanged
/// if `path` is already a valid portable media path, and `None` for files outside those
/// directories or nested in subdirectories.
pub fn to_portable_media_path(path: &Path) -> Option<PathBuf> {
    if let Some(raw) = path.to_str()
        && is_portable_media_path(raw)
    {
        return Some(path.to_path_buf());
    }
    let parent = path.parent()?;
    let filename = path.file_name()?.to_str()?;
    let dirs = [
        (get_image_directory(), IMAGES_SUBDIR),
        (get_audio_directory(), AUDIO_SUBDIR),
        (get_image_occlusion_directory(), IMAGE_OCCLUSIONS_SUBDIR),
    ];
    for (dir, subdir) in dirs {
        if same_dir(parent, &dir) {
            return portable_media_path(subdir, filename);
        }
    }
    None
}

/// Resolves a portable media path (`spares-media/<subdir>/<filename>`) to its absolute path in
/// the current collection's media directory (or the server's configured media directory on WASM).
/// Returns `None` if `raw` is not a valid portable media path.
pub fn resolve_portable_media_path(raw: &str) -> Option<PathBuf> {
    let rest = raw.strip_prefix(PORTABLE_MEDIA_PREFIX)?;
    let (subdir, filename) = rest.split_once('/')?;
    if !is_safe_media_filename(filename) {
        return None;
    }
    let dir = match subdir {
        IMAGES_SUBDIR => get_image_directory(),
        AUDIO_SUBDIR => get_audio_directory(),
        IMAGE_OCCLUSIONS_SUBDIR => get_image_occlusion_directory(),
        _ => return None,
    };
    Some(dir.join(filename))
}

/// Whether `raw` is a valid portable media path (`spares-media/<subdir>/<filename>`).
pub fn is_portable_media_path(raw: &str) -> bool {
    resolve_portable_media_path(raw).is_some()
}

/// Resolves `path` if it is a portable media path, otherwise returns it unchanged.
pub fn resolve_media_path(path: &Path) -> PathBuf {
    path.to_str()
        .and_then(resolve_portable_media_path)
        .unwrap_or_else(|| path.to_path_buf())
}

/// Replaces every valid `spares-media/<subdir>/<filename>` reference in `text` with its resolved
/// absolute path for the current collection.
///
/// When the resolved local path contains whitespace and appears directly inside a Markdown link or
/// image destination `](...)`, it is wrapped in `<...>` so CommonMark/Pandoc parses it cleanly.
pub fn resolve_media_paths_in_text(text: &str) -> String {
    if !text.contains(PORTABLE_MEDIA_PREFIX) {
        return text.to_string();
    }
    let regex = get_or_compile_regex(PORTABLE_MEDIA_REGEX).expect("valid portable media regex");
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for m in regex.find_iter(text).filter_map(Result::ok) {
        let matched = m.as_str();
        let Some(resolved) = resolve_portable_media_path(matched) else {
            continue;
        };
        let Some(resolved_str) = resolved.to_str() else {
            continue;
        };
        out.push_str(&text[last..m.start()]);
        let in_markdown_dest = text[..m.start()].ends_with("](")
            && text[m.end()..].starts_with(|c: char| c == ')' || c.is_ascii_whitespace());
        if in_markdown_dest && resolved_str.chars().any(char::is_whitespace) {
            out.push('<');
            out.push_str(resolved_str);
            out.push('>');
        } else {
            out.push_str(resolved_str);
        }
        last = m.end();
    }
    out.push_str(&text[last..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_collection_media_paths() {
        let image = get_image_directory().join("cell-0123456789ab.png");
        let audio = get_audio_directory().join("clip-0123456789ab.mp3");
        let io = get_image_occlusion_directory().join("brain-0123456789ab_clozes.svg");

        assert_eq!(
            to_portable_media_path(&image),
            Some(PathBuf::from("spares-media/images/cell-0123456789ab.png"))
        );
        assert_eq!(
            to_portable_media_path(&audio),
            Some(PathBuf::from("spares-media/audio/clip-0123456789ab.mp3"))
        );
        assert_eq!(
            to_portable_media_path(&io),
            Some(PathBuf::from(
                "spares-media/image_occlusions/brain-0123456789ab_clozes.svg"
            ))
        );

        assert_eq!(
            resolve_portable_media_path("spares-media/images/cell-0123456789ab.png"),
            Some(image.clone())
        );
        assert_eq!(
            resolve_portable_media_path("spares-media/audio/clip-0123456789ab.mp3"),
            Some(audio.clone())
        );
        assert_eq!(
            resolve_portable_media_path(
                "spares-media/image_occlusions/brain-0123456789ab_clozes.svg"
            ),
            Some(io.clone())
        );

        // Idempotent when already portable
        assert_eq!(
            to_portable_media_path(Path::new("spares-media/images/cell-0123456789ab.png")),
            Some(PathBuf::from("spares-media/images/cell-0123456789ab.png"))
        );
    }

    #[test]
    fn rejects_traversal_and_invalid_portable_paths() {
        for bad in [
            "spares-media/images/../secret.png",
            "spares-media/images/sub/file.png",
            "spares-media/images/.hidden.png",
            "spares-media/images/",
            "spares-media/other/file.png",
            "spares-media/images/a\\b.png",
            "/abs/spares-media/images/file.png",
        ] {
            assert_eq!(resolve_portable_media_path(bad), None, "{bad}");
        }
        // Outside collection media directories returns None
        assert_eq!(
            to_portable_media_path(Path::new("/tmp/outside/file.png")),
            None
        );
        assert_eq!(
            to_portable_media_path(&get_image_directory().join("nested/file.png")),
            None
        );
    }

    #[test]
    fn resolves_portable_paths_in_text_across_syntaxes() {
        let img = get_image_directory().join("cell-0123456789ab.png");
        let clip = get_audio_directory().join("clip-0123456789ab.m4a");
        let input = concat!(
            "![](spares-media/images/cell-0123456789ab.png)\n",
            "#std.image(\"spares-media/images/cell-0123456789ab.png\", width: 80%)\n",
            "\\includegraphics{spares-media/images/cell-0123456789ab.png}\n",
            "[listen](spares-media/audio/clip-0123456789ab.m4a)\n",
            "ignored: /foo/spares-media/images/cell-0123456789ab.png\n",
            "traversal: spares-media/images/../etc/passwd\n",
        );
        let expected = format!(
            "![]({})\n#std.image(\"{}\", width: 80%)\n\\includegraphics{{{}}}\n[listen]({})\nignored: /foo/spares-media/images/cell-0123456789ab.png\ntraversal: spares-media/images/../etc/passwd\n",
            img.display(),
            img.display(),
            img.display(),
            clip.display()
        );
        assert_eq!(resolve_media_paths_in_text(input), expected);
    }
}
