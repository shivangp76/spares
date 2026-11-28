//! Plays a card's audio clips with the configured `audio_player`, and reads its text aloud with
//! `tts_command`, without waiting for them.
//!
//! A clip is an absolute path on the host's machine. With the host on this machine it is played
//! from there. With another host it is downloaded first, from `/api/render-assets` (as the web app
//! does), into this machine's cache, and played from that copy; the next time, the host is asked
//! whether the copy is current (by its `ETag`), so it is not downloaded again.

use std::path::Path;
use std::path::PathBuf;
use std::process::Child;
use std::process::Command;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::Duration;

use reqwest::Client;
use reqwest::StatusCode;
use reqwest::header;
use spares_core::parsers::audio::AudioItem;
use spares_core::parsers::audio::CardAudio;
use spares_core::parsers::audio::Speech;

/// Plays clips one after another in the background. Playing again, or dropping it, stops what
/// was playing.
pub(crate) struct AudioPlayer {
    command: String,
    /// Where clips are downloaded from, when the host isn't on this machine
    clip_host: Option<Arc<ClipHost>>,
    tts_command: Option<String>,
    /// Whether it was said that text is not read without `tts_command`
    told_no_tts: bool,
    current: Option<Playback>,
}

struct Playback {
    stopped: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
}

impl Playback {
    fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Some(child) = self.child.lock().unwrap().as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl AudioPlayer {
    /// `command` is the program and its arguments, to which each clip's path is appended.
    /// `tts_command` reads text aloud (see `tts_command` in `config.toml`). Clips are downloaded
    /// from `clip_host` if given, else played from this machine's paths.
    pub(crate) fn new(
        command: &str,
        tts_command: Option<&str>,
        clip_host: Option<ClipHost>,
    ) -> Self {
        Self {
            command: command.to_string(),
            clip_host: clip_host.map(Arc::new),
            tts_command: tts_command.map(ToString::to_string),
            told_no_tts: false,
            current: None,
        }
    }

    pub(crate) fn stop(&mut self) {
        if let Some(playback) = self.current.take() {
            playback.stop();
        }
    }

    /// Plays `items` in order, after stopping what was playing.
    pub(crate) fn play(&mut self, items: &[AudioItem]) {
        self.stop();
        let mut jobs: Vec<Job> = Vec::new();
        for item in items {
            match item {
                AudioItem::Clip(_) if self.command.trim().is_empty() => {}
                AudioItem::Clip(clip) if self.clip_host.is_some() => {
                    jobs.push(Job::Download(clip.clone()));
                }
                AudioItem::Clip(clip) => {
                    if !Path::new(clip).is_file() {
                        println!("Audio clip not found: {clip}");
                        continue;
                    }
                    jobs.extend(clip_command(&self.command, clip).map(Job::Run));
                }
                AudioItem::Speech(speech) => match &self.tts_command {
                    Some(tts_command) => {
                        let mut args = tts_args(tts_command, speech);
                        if !args.is_empty() {
                            jobs.push(Job::Run((args.remove(0), args)));
                        }
                    }
                    None if !self.told_no_tts => {
                        println!("Set `tts_command` in config.toml to read the card's text aloud.");
                        self.told_no_tts = true;
                    }
                    None => {}
                },
            }
        }
        if jobs.is_empty() {
            return;
        }
        let playback = Playback {
            stopped: Arc::new(AtomicBool::new(false)),
            child: Arc::new(Mutex::new(None)),
        };
        let stopped = playback.stopped.clone();
        let current_child = playback.child.clone();
        let clip_host = self.clip_host.clone();
        let player_command = self.command.clone();
        std::thread::spawn(move || {
            for job in jobs {
                let (program, args) = match job {
                    Job::Run(command) => command,
                    // Downloaded here, so a slow host doesn't hold up showing the card
                    Job::Download(clip) => {
                        if stopped.load(Ordering::SeqCst) {
                            return;
                        }
                        let Some(clip_host) = &clip_host else {
                            continue;
                        };
                        match clip_host.download(&clip) {
                            Ok(file) => {
                                match clip_command(&player_command, &file.display().to_string()) {
                                    Some(command) => command,
                                    None => continue,
                                }
                            }
                            Err(message) => {
                                println!("{message}");
                                continue;
                            }
                        }
                    }
                };
                let mut child_slot = current_child.lock().unwrap();
                if stopped.load(Ordering::SeqCst) {
                    return;
                }
                let spawned = Command::new(&program)
                    .args(&args)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
                match spawned {
                    Ok(child) => *child_slot = Some(child),
                    Err(e) => {
                        println!("Failed to play audio with `{program}`: {e}");
                        return;
                    }
                }
                drop(child_slot);
                // Polled, so `stop` can take the lock to kill the child while it plays
                loop {
                    let mut child_slot = current_child.lock().unwrap();
                    let Some(child) = child_slot.as_mut() else {
                        return;
                    };
                    if !matches!(child.try_wait(), Ok(None)) {
                        *child_slot = None;
                        break;
                    }
                    drop(child_slot);
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
            }
        });
        self.current = Some(playback);
    }

    /// Plays what `card_flipped`'s side reveals: the front's, or those the back adds.
    pub(crate) fn autoplay(&mut self, audio: Option<&CardAudio>, card_flipped: bool) {
        match audio {
            Some(audio) => self.play(if card_flipped {
                &audio.back
            } else {
                &audio.front
            }),
            None => self.stop(),
        }
    }

    /// Plays the front's audio, and then the back's if `card_flipped`.
    pub(crate) fn replay(&mut self, audio: Option<&CardAudio>, card_flipped: bool) {
        let Some(audio) = audio else {
            return;
        };
        let mut items = audio.front.clone();
        if card_flipped {
            items.extend(audio.back.iter().cloned());
        }
        self.play(&items);
    }
}

/// A step of playing a card's audio: a command to run, or a clip to download from the host and
/// then play.
enum Job {
    Run((String, Vec<String>)),
    Download(String),
}

/// The program and arguments that play `clip` with `command` (`audio_player`).
fn clip_command(command: &str, clip: &str) -> Option<(String, Vec<String>)> {
    let mut args = command
        .split_whitespace()
        .map(ToString::to_string)
        .collect::<Vec<_>>();
    if args.is_empty() {
        return None;
    }
    // Prefix a leading `-` so a clip path can never be parsed as a player CLI option.
    let safe_clip = if clip.starts_with('-') {
        format!("./{clip}")
    } else {
        clip.to_string()
    };
    args.push(safe_clip);
    Some((args.remove(0), args))
}

/// A host on another machine, from which clips are downloaded (`/api/render-assets`) into
/// `cache` before they are played.
pub(crate) struct ClipHost {
    base_url: String,
    /// Sends this device's token for the host
    client: Client,
    /// Downloaded clips, each with its `ETag` beside it, named by a hash of the host and the
    /// clip's path there
    cache: PathBuf,
    /// The review's runtime, on which the client's connections run
    runtime: tokio::runtime::Handle,
}

impl ClipHost {
    /// Must be called within the tokio runtime the client is used on.
    pub(crate) fn new(base_url: &str, client: Client, cache: PathBuf) -> Self {
        Self {
            base_url: base_url.to_string(),
            client,
            cache,
            runtime: tokio::runtime::Handle::current(),
        }
    }

    /// Where the copy of `clip` is kept, and where its `ETag` is. The clip's extension is kept,
    /// since some players (`afplay`, `mpv`) tell the format by it.
    fn cache_paths(&self, clip: &str) -> (PathBuf, PathBuf) {
        let key = blake3::hash(format!("{}\n{clip}", self.base_url).as_bytes()).to_hex();
        let key = &key.as_str()[..32];
        let file = match Path::new(clip).extension() {
            Some(extension) => format!("{key}.{}", extension.to_string_lossy()),
            None => key.to_string(),
        };
        (
            self.cache.join(file),
            self.cache.join(format!("{key}.etag")),
        )
    }

    /// The copy of `clip` on this machine, downloaded unless the one there is current. Blocks, so
    /// it isn't to be called on the runtime's threads. The error says why it can't be played.
    fn download(&self, clip: &str) -> Result<PathBuf, String> {
        self.runtime.block_on(self.download_async(clip))
    }

    async fn download_async(&self, clip: &str) -> Result<PathBuf, String> {
        let failed = |e: &dyn std::fmt::Display| {
            format!(
                "Failed to download audio clip {clip} from {}: {e}",
                self.base_url
            )
        };
        let (file, etag_file) = self.cache_paths(clip);
        let cached_etag = file
            .is_file()
            .then(|| std::fs::read_to_string(&etag_file).ok())
            .flatten();
        let mut request = self
            .client
            .get(format!("{}/api/render-assets", self.base_url))
            .query(&[("path", clip)])
            .timeout(Duration::from_secs(60));
        if let Some(etag) = &cached_etag {
            request = request.header(header::IF_NONE_MATCH, etag.trim());
        }
        let response = request.send().await.map_err(|e| failed(&e))?;
        match response.status() {
            StatusCode::NOT_MODIFIED if cached_etag.is_some() => Ok(file),
            StatusCode::OK => {
                let etag = response
                    .headers()
                    .get(header::ETAG)
                    .and_then(|etag| etag.to_str().ok())
                    .map(ToString::to_string);
                let bytes = response.bytes().await.map_err(|e| failed(&e))?;
                std::fs::create_dir_all(&self.cache).map_err(|e| failed(&e))?;
                // Written beside it and moved, so a copy cut short is never played
                let part = file.with_file_name(format!(
                    "{}.part",
                    file.file_name().unwrap_or_default().to_string_lossy()
                ));
                let _ = std::fs::remove_file(&etag_file);
                std::fs::write(&part, &bytes).map_err(|e| failed(&e))?;
                std::fs::rename(&part, &file).map_err(|e| failed(&e))?;
                if let Some(etag) = etag {
                    let _ = std::fs::write(&etag_file, etag);
                }
                Ok(file)
            }
            StatusCode::NOT_FOUND => Err(format!(
                "{} has no copy of the audio clip {clip}. Render the note on the machine that has \
                 the clip, then sync.",
                self.base_url
            )),
            status => {
                let message = response
                    .json::<serde_json::Value>()
                    .await
                    .ok()
                    .and_then(|json| json.get("message")?.as_str().map(ToString::to_string))
                    .unwrap_or_else(|| status.to_string());
                Err(failed(&message))
            }
        }
    }
}

/// Keeps a TTS option value (`{lang}`, `{voice}`) from injecting CLI flags or control characters.
fn safe_tts_option(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.starts_with('-') || trimmed.chars().any(char::is_control) {
        return None;
    }
    Some(trimmed.to_string())
}

/// The program and arguments that read `speech` aloud with `tts_command` (see `tts_command` in
/// this machine's `config.toml`).
fn tts_args(tts_command: &str, speech: &Speech) -> Vec<String> {
    let Speech { text, voice } = speech;
    // Prevent card text beginning with `-` from being interpreted as a CLI flag by TTS binaries.
    let safe_text = if text.starts_with('-') {
        format!(" {text}")
    } else {
        text.clone()
    };
    let values = [
        ("{text}", Some(safe_text.clone())),
        (
            "{lang}",
            voice
                .lang
                .as_deref()
                .map(|lang| lang.replace('_', "-"))
                .and_then(|lang| safe_tts_option(&lang)),
        ),
        ("{voice}", voice.voice.as_deref().and_then(safe_tts_option)),
        ("{speed}", voice.speed.map(|speed| speed.to_string())),
    ];
    let mut args = tts_command
        .split_whitespace()
        .filter_map(|arg| {
            let mut arg = arg.to_string();
            for (placeholder, value) in &values {
                if arg.contains(placeholder) {
                    arg = arg.replace(placeholder, value.as_deref()?);
                }
            }
            Some(arg)
        })
        .collect::<Vec<_>>();
    if !tts_command.contains("{text}") {
        args.push(safe_text);
    }
    args
}

impl Drop for AudioPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;
    use std::time::Instant;

    use spares_core::parsers::tts::TtsVoice;

    use super::*;

    #[test]
    fn test_play_in_order_and_stop() {
        let dir = std::env::temp_dir().join(format!("spares-audio-player-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let clips = ["a.mp3", "b.mp3"].map(|name| {
            let path = dir.join(name);
            std::fs::write(&path, "").unwrap();
            path.display().to_string()
        });
        let log = dir.join("log");
        let script = dir.join("player.sh");
        std::fs::write(
            &script,
            format!("#!/bin/sh\necho \"$1\" >> {}\n", log.display()),
        )
        .unwrap();
        let mut player = AudioPlayer::new(&format!("sh {}", script.display()), None, None);
        let missing = dir.join("missing.mp3").display().to_string();
        player.play(&[clips[0].clone(), missing, clips[1].clone()].map(AudioItem::Clip));
        let start = Instant::now();
        while std::fs::read_to_string(&log).map_or(0, |log| log.lines().count()) < 2 {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "clips were not played"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            std::fs::read_to_string(&log).unwrap(),
            format!("{}\n{}\n", clips[0], clips[1])
        );

        // Stopping kills the clip playing and skips the rest
        let sleeper = dir.join("sleeper.sh");
        std::fs::write(&sleeper, "#!/bin/sh\nsleep 5\n").unwrap();
        let mut player = AudioPlayer::new(&format!("sh {}", sleeper.display()), None, None);
        player.play(&clips.clone().map(AudioItem::Clip));
        std::thread::sleep(Duration::from_millis(200));
        let start = Instant::now();
        drop(player);
        assert!(start.elapsed() < Duration::from_secs(2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Waits until `log` has `lines` lines, and returns it.
    fn wait_for_lines(log: &Path, lines: usize) -> String {
        let start = Instant::now();
        loop {
            let text = std::fs::read_to_string(log).unwrap_or_default();
            if text.lines().count() >= lines {
                return text;
            }
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "clips were not played: {text:?}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_play_clips_from_another_host() {
        use std::collections::HashMap;
        use std::sync::atomic::AtomicUsize;

        use axum::extract::Query;
        use axum::http::HeaderMap;

        let dir = std::env::temp_dir().join(format!(
            "spares-audio-player-host-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        // A host with one clip, which counts the times it sends it
        let sent = Arc::new(AtomicUsize::new(0));
        let router = axum::Router::new().route(
            "/api/render-assets",
            axum::routing::get({
                let sent = Arc::clone(&sent);
                async move |Query(query): Query<HashMap<String, String>>, headers: HeaderMap| {
                    if query.get("path").map(String::as_str) != Some("/host/audio/rec.mp3") {
                        return (StatusCode::NOT_FOUND, HeaderMap::new(), Vec::new());
                    }
                    let mut response_headers = HeaderMap::new();
                    response_headers.insert(header::ETAG, "\"h1\"".parse().unwrap());
                    if headers
                        .get(header::IF_NONE_MATCH)
                        .is_some_and(|etag| etag == "\"h1\"")
                    {
                        return (StatusCode::NOT_MODIFIED, response_headers, Vec::new());
                    }
                    sent.fetch_add(1, Ordering::SeqCst);
                    (StatusCode::OK, response_headers, b"clip bytes".to_vec())
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, router).await });

        // Logs each path it is given, and the contents of the file there
        let log = dir.join("log");
        let script = dir.join("player.sh");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\necho \"$1 $(cat \"$1\")\" >> {}\n",
                log.display()
            ),
        )
        .unwrap();
        let cache = dir.join("cache");
        let mut player = AudioPlayer::new(
            &format!("sh {}", script.display()),
            None,
            Some(ClipHost::new(&base_url, Client::new(), cache.clone())),
        );
        let clip = AudioItem::Clip("/host/audio/rec.mp3".to_string());
        // The host has no copy of the second, and the third is played after it
        let items = [
            clip.clone(),
            AudioItem::Clip("/host/audio/gone.mp3".to_string()),
            clip,
        ];
        tokio::task::block_in_place(|| player.play(&items));
        let text = tokio::task::block_in_place(|| wait_for_lines(&log, 2));
        let lines = text.lines().collect::<Vec<_>>();
        assert_eq!(lines.len(), 2);
        let (played_file, contents) = lines[0].split_once(' ').unwrap();
        assert_eq!(lines[1], lines[0]);
        assert!(Path::new(played_file).starts_with(&cache), "{played_file}");
        assert_eq!(
            Path::new(played_file).extension(),
            Some("mp3".as_ref()),
            "{played_file}"
        );
        assert_eq!(contents, "clip bytes");
        // The second time it was current, so it was sent only once
        assert_eq!(sent.load(Ordering::SeqCst), 1);

        // Playing again revalidates the copy instead of downloading it
        tokio::task::block_in_place(|| player.play(&items[..1]));
        let text = tokio::task::block_in_place(|| wait_for_lines(&log, 3));
        assert_eq!(text.lines().nth(2), Some(lines[0]));
        assert_eq!(sent.load(Ordering::SeqCst), 1);
        drop(player);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_tts_args() {
        let speech = |lang: Option<&str>, voice: Option<&str>| Speech {
            text: "bonjour à tous".to_string(),
            voice: TtsVoice {
                lang: lang.map(ToString::to_string),
                speed: Some(0.8),
                voice: voice.map(ToString::to_string),
            },
        };
        assert_eq!(
            tts_args("say --voice={voice} {text}", &speech(None, Some("Thomas"))),
            ["say", "--voice=Thomas", "bonjour à tous"]
        );
        // An argument without its value is left out
        assert_eq!(
            tts_args("say --voice={voice} {text}", &speech(Some("fr_FR"), None)),
            ["say", "bonjour à tous"]
        );
        // Without `{text}`, the text comes last
        assert_eq!(
            tts_args(
                "espeak-ng -v {lang} -s {speed}",
                &speech(Some("fr_FR"), None)
            ),
            ["espeak-ng", "-v", "fr-FR", "-s", "0.8", "bonjour à tous"]
        );
        // Leading `-` in text or voice/lang cannot inject CLI flags
        let hostile = Speech {
            text: "-f /etc/passwd".to_string(),
            voice: TtsVoice {
                lang: Some("--bad".to_string()),
                speed: None,
                voice: Some("-o".to_string()),
            },
        };
        assert_eq!(
            tts_args("say --voice={voice} {text}", &hostile),
            ["say", " -f /etc/passwd"]
        );
        assert_eq!(
            clip_command("afplay", "-evil.mp3"),
            Some(("afplay".to_string(), vec!["./-evil.mp3".to_string()]))
        );
    }
}
