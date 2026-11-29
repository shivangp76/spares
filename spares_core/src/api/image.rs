//! Images pasted or dropped into a note in the browser.
//!
//! Notes refer to images by absolute path, e.g. `![](/Users/me/media/cell.png)` in Markdown or
//! `#image("/Users/me/media/cell.png")` in Typst. In the web app, paste or drop an image into a
//! note's editor to insert it, from your files or from a web page. It is stored in `images` in the
//! data directory, and inserted where it was pasted or dropped, in the note's syntax:
//! - Markdown: `![](…)`
//! - Typst: `#std.image("…", width: 80%)`
//! - LaTeX: `\includegraphics[…]{…}`, or `\includesvg[…]{…}` for an SVG. Your template must load
//!   the `graphicx` (or `svg`) package.
//!
//! Supported formats are png, jpg, jpeg, gif, webp, bmp and svg. A paste that also has text, such
//! as cells copied from a spreadsheet, pastes the text. Like image occlusions made in the web app,
//! uploaded images are stored on the server, not copied to your laptop.
//!
//! Notes refer to images by absolute path, so the browser cannot hand the server files of its own.
//! Instead, it uploads the image, which is stored in the image directory, and inserts the
//! returned snippet, which refers to the stored file.
//!
//! Images dragged from a web page are often not files the browser can hand over, only the
//! image's URL, which the server downloads instead (see [`create_image_from_url`]).
//!
//! Unlike image occlusions, nothing is ever written into a stored image, so files are named by
//! their contents: uploading the same image again reuses its file.

use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;
use sqlx::sqlite::SqlitePool;

use crate::Error;
use crate::api::image_occlusion::HASH_LENGTH;
use crate::api::image_occlusion::image_extension;
use crate::api::image_occlusion::other_error;
use crate::api::image_occlusion::sanitized_stem;
use crate::config::get_media_dir;
use crate::parsers::Parseable;
use crate::parsers::media_paths::to_portable_media_path;
use crate::platform::create_dir_all;
use crate::platform::is_file;
use crate::platform::rename;
use crate::platform::write;

#[derive(Debug, Deserialize, Serialize)]
pub struct CreateImageResponse {
    /// The stored image.
    pub path: PathBuf,
    /// The image in the parser's syntax, ready to insert into a note.
    pub snippet: String,
}

/// Where images uploaded for notes are stored. In a browser, where the server stores them (see
/// [`crate::platform`]).
pub fn get_image_directory() -> PathBuf {
    #[cfg(target_family = "wasm")]
    if let Some(dirs) = crate::platform::media_dirs() {
        return dirs.image;
    }
    get_media_dir().join("images")
}

/// Stores `image` in the image directory and returns its path. `image_filename` is only used for
/// the stem and extension of the stored name.
fn store_image(image: &[u8], image_filename: &str) -> Result<PathBuf, Error> {
    let extension = image_extension(image_filename)?;
    let stem = sanitized_stem(image_filename, "image");
    let hash = blake3::hash(image).to_hex();
    let directory = get_image_directory();
    create_dir_all(&directory).map_err(|e| Error::Io {
        description: format!("Failed to create {}", directory.display()),
        source: e,
    })?;
    let path = directory.join(format!("{stem}-{}.{extension}", &hash[..HASH_LENGTH]));
    if !is_file(&path) {
        // Write then rename so a partially written image is never rendered
        let temp_path = path.with_extension(format!("{extension}.tmp"));
        write(&temp_path, image)
            .and_then(|()| rename(&temp_path, &path))
            .map_err(|e| Error::Io {
                description: format!("Failed to write {}", path.display()),
                source: e,
            })?;
    }
    Ok(path)
}

/// Stores an image and returns the snippet to insert into a note with the given parser.
pub async fn create_image(
    db: &SqlitePool,
    parser_id: i64,
    image: &[u8],
    image_filename: &str,
    all_parsers: &[fn() -> Box<dyn Parseable>],
) -> Result<CreateImageResponse, Error> {
    let parser = crate::parsers::find_parser_by_id(db, parser_id, all_parsers).await?;
    let path = store_image(image, image_filename)?;
    let snippet_path = to_portable_media_path(&path).unwrap_or_else(|| path.clone());
    let snippet = parser.construct_image(&snippet_path);
    Ok(CreateImageResponse { path, snippet })
}

/// The largest image downloaded by [`create_image_from_url`], as for uploads.
pub const MAX_IMAGE_SIZE: usize = 64 * 1024 * 1024;

#[cfg(not(target_family = "wasm"))]
const DOWNLOAD_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// The extension of images of `content_type`, if cards can show them.
fn content_type_extension(content_type: &str) -> Option<&'static str> {
    let essence = content_type.split(';').next().unwrap_or_default().trim();
    match essence.to_lowercase().as_str() {
        "image/png" => Some("png"),
        "image/jpeg" => Some("jpg"),
        "image/gif" => Some("gif"),
        "image/webp" => Some("webp"),
        "image/bmp" => Some("bmp"),
        "image/svg+xml" => Some("svg"),
        _ => None,
    }
}

/// The name to store an image downloaded from `url` under: the URL's file name, with the extension
/// of `content_type` if the name has no supported one.
fn downloaded_image_filename(url: &reqwest::Url, content_type: Option<&str>) -> String {
    let name = url
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .unwrap_or_default();
    if image_extension(name).is_ok() {
        return name.to_string();
    }
    let stem = Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let extension = content_type
        .and_then(content_type_extension)
        .unwrap_or_default();
    format!("{stem}.{extension}")
}

/// Whether `ip` is globally routable (not loopback, private, link-local, CGNAT, multicast, etc.).
#[cfg(not(target_family = "wasm"))]
fn is_public_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            let is_cgnat = a == 100 && (b & 0xc0) == 64;
            let is_reserved = a >= 240 || a == 0;
            !v4.is_loopback()
                && !v4.is_private()
                && !v4.is_link_local()
                && !v4.is_broadcast()
                && !v4.is_documentation()
                && !v4.is_unspecified()
                && !v4.is_multicast()
                && !is_cgnat
                && !is_reserved
        }
        std::net::IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public_ip(std::net::IpAddr::V4(v4));
            }
            let [first, second, third, fourth, ..] = v6.segments();
            let is_unique_local = (first & 0xfe00) == 0xfc00;
            let is_link_local = (first & 0xffc0) == 0xfe80;
            let is_site_local = (first & 0xffc0) == 0xfec0;
            let is_documentation = first == 0x2001 && second == 0x0db8;
            let is_nat64 = first == 0x0064 && second == 0xff9b;
            let is_discard = first == 0x0100 && second == 0 && third == 0 && fourth == 0;
            let is_teredo = first == 0x2001 && second == 0x0000;
            let is_benchmarking = first == 0x2001 && second == 0x0002 && third == 0;
            let is_orchid = first == 0x2001 && (second & 0xfff0) == 0x0010;
            let is_orchidv2 = first == 0x2001 && (second & 0xfff0) == 0x0020;
            !v6.is_loopback()
                && !v6.is_unspecified()
                && !v6.is_multicast()
                && !is_unique_local
                && !is_link_local
                && !is_site_local
                && !is_documentation
                && !is_nat64
                && !is_discard
                && !is_teredo
                && !is_benchmarking
                && !is_orchid
                && !is_orchidv2
        }
    }
}

/// Resolves `url`'s host, rejects any non-public IP address (SSRF protection), and returns the
/// validated socket addresses so the HTTP client can pin them and avoid DNS rebinding.
#[cfg(not(target_family = "wasm"))]
async fn check_url_public(
    url: &reqwest::Url,
) -> Result<(String, Vec<std::net::SocketAddr>), Error> {
    let host = url
        .host_str()
        .ok_or_else(|| other_error(format!("URL has no host: {url}")))?;
    let port = url
        .port_or_known_default()
        .ok_or_else(|| other_error(format!("URL has no known port: {url}")))?;
    // Trim IPv6 brackets if present
    let bare_host = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = bare_host.parse::<std::net::IpAddr>() {
        if !is_public_ip(ip) {
            return Err(other_error(format!(
                "Refusing to download from non-public address {ip}"
            )));
        }
        return Ok((
            bare_host.to_string(),
            vec![std::net::SocketAddr::new(ip, port)],
        ));
    }
    let addrs: Vec<std::net::SocketAddr> = tokio::net::lookup_host((bare_host, port))
        .await
        .map_err(|e| other_error(format!("Could not resolve host {host}: {e}")))?
        .collect();
    if addrs.is_empty() {
        return Err(other_error(format!("Could not resolve host {host}")));
    }
    for addr in &addrs {
        if !is_public_ip(addr.ip()) {
            return Err(other_error(format!(
                "Refusing to download from {host}: resolves to non-public address {}",
                addr.ip()
            )));
        }
    }
    Ok((bare_host.to_string(), addrs))
}

/// Downloads the image at `url`, an http or https URL, and stores it as [`create_image`] does.
pub async fn create_image_from_url(
    db: &SqlitePool,
    parser_id: i64,
    url: &str,
    all_parsers: &[fn() -> Box<dyn Parseable>],
) -> Result<CreateImageResponse, Error> {
    #[cfg_attr(target_family = "wasm", allow(unused_mut))]
    let mut current_url =
        reqwest::Url::parse(url).map_err(|e| other_error(format!("Invalid URL {url}: {e}")))?;
    if !matches!(current_url.scheme(), "http" | "https") {
        return Err(other_error(format!(
            "Only http and https images can be downloaded, not {current_url}"
        )));
    }
    let too_large = || {
        other_error(format!(
            "{url} is larger than {} MB",
            MAX_IMAGE_SIZE / 1024 / 1024
        ))
    };

    #[cfg(not(target_family = "wasm"))]
    let response = {
        const MAX_REDIRECTS: usize = 5;
        let mut hops = 0;
        loop {
            let (bare_host, addrs) = check_url_public(&current_url).await?;
            // Pin the validated addresses so a second DNS lookup cannot rebind to a private IP.
            let mut builder = reqwest::Client::builder()
                .timeout(DOWNLOAD_TIMEOUT)
                .redirect(reqwest::redirect::Policy::none());
            if bare_host.parse::<std::net::IpAddr>().is_err() {
                builder = builder.resolve_to_addrs(&bare_host, &addrs);
            }
            let client = builder.build()?;
            let resp = client.get(current_url.clone()).send().await?;
            if resp.status().is_redirection()
                && let Some(location) = resp
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|v| v.to_str().ok())
            {
                if hops >= MAX_REDIRECTS {
                    return Err(other_error(format!("Too many redirects fetching {url}")));
                }
                let next = current_url
                    .join(location)
                    .map_err(|e| other_error(format!("Invalid redirect URL {location}: {e}")))?;
                if !matches!(next.scheme(), "http" | "https") {
                    return Err(other_error(format!(
                        "Refusing redirect to unsupported scheme: {next}"
                    )));
                }
                current_url = next;
                hops += 1;
                continue;
            }
            break resp.error_for_status()?;
        }
    };
    #[cfg(target_family = "wasm")]
    let response = reqwest::Client::new()
        .get(current_url.clone())
        .send()
        .await?
        .error_for_status()?;

    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    // Require an explicit image/* Content-Type so error pages or non-image endpoints aren't stored.
    match content_type.as_deref() {
        Some(t) if t.trim_start().to_ascii_lowercase().starts_with("image/") => {}
        Some(t) => {
            return Err(other_error(format!("{url} is not an image, but {t}")));
        }
        None => {
            return Err(other_error(format!(
                "{url} did not return an image Content-Type"
            )));
        }
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_IMAGE_SIZE as u64)
    {
        return Err(too_large());
    }
    let image = read_image(response, too_large).await?;
    let filename = downloaded_image_filename(&current_url, content_type.as_deref());
    create_image(db, parser_id, &image, &filename, all_parsers).await
}

/// The body of `response`, stopping once it is larger than [`MAX_IMAGE_SIZE`].
#[cfg(not(target_family = "wasm"))]
async fn read_image(
    mut response: reqwest::Response,
    too_large: impl Fn() -> Error,
) -> Result<Vec<u8>, Error> {
    let mut image = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        image.extend_from_slice(&chunk);
        if image.len() > MAX_IMAGE_SIZE {
            return Err(too_large());
        }
    }
    Ok(image)
}

/// The body of `response`. The browser's `fetch` can't be read in chunks, so the size is checked
/// once it has all arrived.
#[cfg(target_family = "wasm")]
async fn read_image(
    response: reqwest::Response,
    too_large: impl Fn() -> Error,
) -> Result<Vec<u8>, Error> {
    let image = response.bytes().await?;
    if image.len() > MAX_IMAGE_SIZE {
        return Err(too_large());
    }
    Ok(image.to_vec())
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use serde_json::Map;

    use super::*;
    use crate::api::note::create_notes;
    use crate::api::parser::tests::create_parser_helper;
    use crate::parsers::get_all_parsers;
    use crate::schema::note::CreateNoteRequest;
    use crate::schema::note::CreateNotesRequest;

    const IMAGE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"/>"#;

    #[test]
    fn test_store_names_images_by_contents() {
        let path = store_image(IMAGE, "Pasted image!.SVG").unwrap();
        assert_eq!(path.parent().unwrap(), get_image_directory());
        let name = path.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with("Pasted_image_-"), "{name}");
        assert_eq!(path.extension().unwrap(), "svg");
        assert_eq!(std::fs::read(&path).unwrap(), IMAGE);

        // The same image is stored once, even when uploaded again under its stored name
        assert_eq!(store_image(IMAGE, "Pasted image!.svg").unwrap(), path);
        assert_eq!(store_image(IMAGE, name).unwrap(), path);
        // A different image gets its own file
        let other = br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"/>"#;
        assert_ne!(store_image(other, "Pasted image!.svg").unwrap(), path);
    }

    #[test]
    fn test_downloaded_image_filename() {
        let name = |url: &str, content_type: Option<&str>| {
            downloaded_image_filename(&reqwest::Url::parse(url).unwrap(), content_type)
        };
        assert_eq!(name("https://a.org/img/cell.PNG?w=2", None), "cell.PNG");
        assert_eq!(
            name("https://a.org/render/cell?id=1", Some("image/jpeg; q=1")),
            "cell.jpg"
        );
        assert_eq!(
            name("https://a.org/photo.jfif", Some("image/jpeg")),
            "photo.jpg"
        );
        assert_eq!(name("https://a.org/", Some("image/webp")), ".webp");
        // Left for `store_image` to reject
        assert_eq!(
            name("https://a.org/photo.heic", Some("image/heic")),
            "photo."
        );
    }

    #[sqlx::test]
    async fn test_create_image_from_url_rejects_other_schemes(pool: SqlitePool) -> () {
        let parser = create_parser_helper(&pool, "markdown").await;
        for url in [
            "file:///etc/passwd",
            "data:image/png;base64,AA==",
            "not a url",
        ] {
            assert!(
                create_image_from_url(&pool, parser.id, url, &get_all_parsers())
                    .await
                    .is_err(),
                "{url}"
            );
        }
    }

    #[test]
    fn test_store_rejects_unsupported_formats() {
        assert!(store_image(b"text", "notes.txt").is_err());
        assert!(store_image(IMAGE, "no_extension").is_err());
    }

    #[sqlx::test]
    async fn test_snippet_creates_a_note_for_every_parser(pool: SqlitePool) -> () {
        for parser_name in ["markdown", "typst", "latex-note"] {
            let parser = create_parser_helper(&pool, parser_name).await;
            let created = create_image(&pool, parser.id, IMAGE, "a.svg", &get_all_parsers())
                .await
                .unwrap();
            let portable = to_portable_media_path(&created.path).unwrap();
            assert!(
                created.snippet.contains(portable.to_str().unwrap()),
                "{parser_name}: {}",
                created.snippet
            );
            let (cloze_start, cloze_end) =
                crate::parsers::find_parser(parser_name, &get_all_parsers())
                    .unwrap()
                    .construct_cloze("");
            create_notes(
                &pool,
                CreateNotesRequest {
                    parser_id: parser.id,
                    requests: vec![CreateNoteRequest {
                        data: format!("{cloze_start}A{cloze_end} next to\n{}\n", created.snippet),
                        keywords: Vec::new(),
                        tags: Vec::new(),
                        is_suspended: false,
                        custom_data: Map::new(),
                    }],
                },
                Utc::now(),
                &get_all_parsers(),
                true,
            )
            .await
            .unwrap();
        }
    }
}
