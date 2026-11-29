//! `spares_frontend`: runs the web app's dev server, or the standalone image occlusion editor.
//!
//! # Image occlusion editor
//!
//! The editor is SVG-Edit (the `svgedit` submodule, a fork with the `ext-spares` extension). Its
//! initial style comes from `[image_occlusion.editor]` in `config.toml` (documented on
//! `ImageOcclusionEditorConfig` in `spares_core`). Press `?` in the editor, or choose
//! "Keyboard Shortcuts" in its main menu, to list its keyboard shortcuts.
//!
//! In the web app, it is embedded in an iframe with `?embedded=1`. The extension then hides its
//! own open/save tools and exposes `window.sparesBridge` to the frontend:
//! - In a note's editor (Notes → New note, or a note's detail), click "Insert image occlusion".
//!   Or open the "Image Occlusion" page to get a block to paste into a note written elsewhere.
//! - Choose, paste or drop an image, then draw clozes on the Clozes layer and markup on the
//!   Markup layer. Add a cloze settings string to clozes, as needed.
//! - Click "Save and insert". The server stores the image and clozes in its image occlusion
//!   directory and returns the block in the note's parser syntax.
//! - To change an existing image occlusion, open its note and click "Edit image occlusion N".
//!   Each save stores a new pair of files and updates the note, so the change can be undone.
//!   Stored files are never overwritten since card orders are written into them.
//!
//! The standalone editor (`spares_frontend image-occlusion`) is for those who only use the CLI:
//! - Run `spares_frontend image-occlusion [--image <PATH>]` (or `spares_frontend io`). The page
//!   opens with the image as its background, if given; otherwise, click "Change Background Image"
//!   and choose an image. Each run is its own instance, on the next free port.
//! - Add markup and clozes to the appropriate layer. Add cloze settings strings to clozes, as
//!   needed.
//! - Click "Save SVG", then use a snippet to insert the image occlusion into the note.
//!
//! Requirements of the standalone editor:
//! - Multiple instances can be run at once.
//! - It is a webpage, so that multiple instances can easily be managed. It is just a utility.
//! - It stays separate from the main UI, for people who only use the CLI, and so both can run
//!   at the same time.
//!
//! Potentially useful links:
//! - <https://github.com/SVG-Edit/svgedit>
//! - Method Draw (alternative to SVG-Edit): <https://github.com/methodofaction/Method-Draw/tree/master>
//!   - Addon using this Method Draw: <https://github.com/BlueGreenMagick/Image-Editor>
//! - SVG-Edit in Tauri: <https://github.com/brenoepics/svgedit-app>

use std::path::PathBuf;
use std::process::Command;
use std::process::exit;

use clap::CommandFactory;
use clap::Parser;
use clap::Subcommand;
use spares_core::api::image_occlusion::get_image_occlusion_editor_config;

#[derive(Parser)]
#[command(version)]
struct Args {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Open the standalone image occlusion editor
    #[command(visible_alias = "io")]
    ImageOcclusion {
        /// Image to open the editor with, as its background
        #[arg(long)]
        image: Option<PathBuf>,
    },
}

fn find_frontend_dir() -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os("SPARES_FRONTEND_SRC_DIR") {
        let path = PathBuf::from(dir);
        if path.join("package.json").is_file() {
            return Ok(path);
        }
        return Err(format!(
            "SPARES_FRONTEND_SRC_DIR ({}) does not contain package.json",
            path.display()
        ));
    }
    if let Some(dir) = std::env::var_os("SPARES_FRONTEND_DIR") {
        let path = PathBuf::from(dir);
        if path.join("package.json").is_file() {
            return Ok(path);
        }
        // `SPARES_FRONTEND_DIR` is also used by `spares_server` to point to the built `dist/`
        // directory (which has `index.html`, not `package.json`). Fall through to source checkout
        // lookup in that case instead of failing.
        if !path.join("index.html").is_file() {
            return Err(format!(
                "SPARES_FRONTEND_DIR ({}) does not contain package.json (for the frontend source \
                 checkout, set SPARES_FRONTEND_SRC_DIR)",
                path.display()
            ));
        }
    }
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("frontend");
    if manifest_dir.join("package.json").is_file() {
        return Ok(manifest_dir);
    }
    if let Ok(cwd) = std::env::current_dir() {
        let local = cwd.join("spares_frontend").join("frontend");
        if local.join("package.json").is_file() {
            return Ok(local);
        }
    }
    Err(
        "Could not locate the spares frontend directory. Run from a spares source checkout or \
         set SPARES_FRONTEND_SRC_DIR to the path of `spares_frontend/frontend`."
            .to_string(),
    )
}

fn find_runner() -> &'static str {
    let has = |bin: &str| {
        std::env::var_os("PATH")
            .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(bin).is_file()))
    };
    if has("bun") { "bun" } else { "npm" }
}

fn main() {
    // Answers shell completion requests (COMPLETE=zsh) and exits.
    clap_complete::CompleteEnv::with_factory(Args::command).complete();
    let args = Args::parse();
    let frontend_dir = find_frontend_dir().unwrap_or_else(|e| {
        eprintln!("{e}");
        exit(1);
    });
    let script = match args.command {
        Some(Commands::ImageOcclusion { .. }) => "start-image-occlusion",
        None => "start-main",
    };

    let runner = find_runner();
    let mut command = Command::new(runner);
    command.args(["run", script]).current_dir(&frontend_dir);
    if let Some(Commands::ImageOcclusion { image }) = &args.command {
        // Served to the editor by the dev server. Each instance has its own.
        let config = get_image_occlusion_editor_config().unwrap_or_else(|e| {
            eprintln!("Failed to read the image occlusion editor config: {e}");
            exit(1);
        });
        command.env(
            "SPARES_IMAGE_OCCLUSION_EDITOR_CONFIG",
            serde_json::to_string(&config).expect("The config serializes"),
        );
        if let Some(image) = image {
            // The dev server runs elsewhere, so it is given an absolute path
            let image = image
                .canonicalize()
                .ok()
                .filter(|image| image.is_file())
                .unwrap_or_else(|| {
                    eprintln!("No image at {}", image.display());
                    exit(1);
                });
            command.env("SPARES_IMAGE_OCCLUSION_BACKGROUND", image);
        }
    }
    let status = command.status().unwrap_or_else(|e| {
        eprintln!("Failed to start {runner}: {e}");
        exit(1);
    });

    if !status.success() {
        eprintln!("{runner} run {script} failed with status: {status}");
        exit(1);
    }
}
