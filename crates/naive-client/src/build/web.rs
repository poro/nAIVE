//! `naive build --target web`: a static website that plays the game in a
//! browser.
//!
//! The page and the web player (the engine built for WebAssembly, see
//! `crates/naive-web`) come from a web player folder; the game's content goes
//! in `game/`, with `files.json`, the list of files the page fetches. The
//! result, `dist/<name>-web`, runs from any static web server.

use std::fs;
use std::path::{Path, PathBuf};

use super::{
    copy_game_content, prepare_shaders, reject_symlink, validate_bundle_name,
    validate_project_content, GAME_DIR,
};
use crate::project_config::NaiveConfig;

/// The `--target` value for a browser build.
pub const WEB_TARGET: &str = "web";

/// What a web player folder holds: the page, its scripts and the engine.
pub(super) const PLAYER_FILES: &[&str] = &[
    "index.html",
    "main.js",
    "audio-unlock.js",
    "pkg/naive_web.js",
    "pkg/naive_web_bg.wasm",
];

/// Written by `scripts/build-web.sh` beside the player files: which engine
/// version the player is.
pub(super) const PLAYER_MANIFEST: &str = "naive-web-player.json";

/// The game's content goes in `game/`, as in a native bundle, minus tests.
const WEB_CONTENT_DIRS: &[&str] = &[
    "scenes",
    "logic",
    "assets",
    "shaders",
    "pipelines",
    "input",
    "events",
];

pub(super) fn bundle_web(config: &NaiveConfig, project_root: &Path) -> Result<PathBuf, String> {
    let player = find_web_player()?;
    bundle_web_with_player(config, project_root, &player)
}

/// Where the web player is, in the order tried:
///
/// 1. `NAIVE_WEB_PLAYER`, a folder (for example `web/` after
///    `scripts/build-web.sh`).
/// 2. `../share/naive/web` beside this binary, where Homebrew installs it.
/// 3. `naive-web-player/` beside this binary, as the release tarball unpacks.
/// 4. `web/` in the source checkout this binary was built in.
fn find_web_player() -> Result<PathBuf, String> {
    if let Some(folder) = std::env::var_os("NAIVE_WEB_PLAYER") {
        let folder = PathBuf::from(folder);
        check_player(&folder).map_err(|missing| {
            format!(
                "NAIVE_WEB_PLAYER is {}, which has no {missing}. Point it at a web player \
                 folder, such as web/ after scripts/build-web.sh.",
                folder.display()
            )
        })?;
        return Ok(folder);
    }
    let exe = std::env::current_exe().map_err(|e| format!("Failed to find this binary: {e}"))?;
    let exe_dir = exe.parent().ok_or("This binary has no parent directory")?;
    let candidates = [
        exe_dir.join("../share/naive/web"),
        exe_dir.join("naive-web-player"),
        exe_dir.join("../../web"),
    ];
    candidates
        .into_iter()
        .find(|folder| check_player(folder).is_ok())
        .ok_or_else(|| {
            format!(
                "No web player found for this naive ({}). Install naive with Homebrew, which \
                 includes it; or unpack naive-web-player-{}.tar.gz from the release beside this \
                 binary; or build one with scripts/build-web.sh and set NAIVE_WEB_PLAYER to its \
                 web/ folder.",
                exe.display(),
                env!("CARGO_PKG_VERSION")
            )
        })
}

/// The first player file `folder` lacks, if any.
fn check_player(folder: &Path) -> Result<(), &'static str> {
    match PLAYER_FILES
        .iter()
        .find(|file| !folder.join(file).is_file())
    {
        Some(missing) => Err(missing),
        None => Ok(()),
    }
}

/// The engine version a player folder says it is, if it says.
fn player_version(folder: &Path) -> Option<String> {
    let manifest = fs::read_to_string(folder.join(PLAYER_MANIFEST)).ok()?;
    let manifest: serde_json::Value = serde_json::from_str(&manifest).ok()?;
    manifest["version"].as_str().map(str::to_string)
}

pub(super) fn bundle_web_with_player(
    config: &NaiveConfig,
    project_root: &Path,
    player: &Path,
) -> Result<PathBuf, String> {
    let folder = folder_name(&config.name);
    validate_bundle_name(&folder)?;
    check_player(player)
        .map_err(|missing| format!("The web player {} has no {missing}", player.display()))?;
    let engine_version = env!("CARGO_PKG_VERSION");
    match player_version(player) {
        Some(version) if version == engine_version => {}
        Some(version) => eprintln!(
            "Warning: the web player is nAIVE {version} but this naive is {engine_version}; \
             the game may not load the same way."
        ),
        None => eprintln!(
            "Warning: {} has no {PLAYER_MANIFEST}, so its engine version is unknown.",
            player.display()
        ),
    }

    let dist_name = format!("{folder}-web");
    let project_root = project_root.canonicalize().map_err(|e| e.to_string())?;
    let dist_parent = project_root.join("dist");
    reject_symlink(&dist_parent)?;
    reject_symlink(&dist_parent.join(&dist_name))?;
    let dist_dir = crate::project_path::resolve(&project_root, Path::new("dist").join(&dist_name))?;

    validate_project_content(&project_root)?;
    let shaders = prepare_shaders(config, &project_root)?;

    println!("Building {} for the web...", config.name);
    if dist_dir.exists() {
        fs::remove_dir_all(&dist_dir).map_err(|e| format!("Failed to clean dist/: {e}"))?;
    }
    let game_dir = dist_dir.join(GAME_DIR);
    fs::create_dir_all(&game_dir)
        .map_err(|e| format!("Failed to create {}: {e}", game_dir.display()))?;

    let mut total_size = 0u64;
    for file in PLAYER_FILES {
        total_size += super::copy_project_file(&player.join(file), &dist_dir.join(file))?;
    }
    total_size += copy_game_content(&project_root, &shaders, &game_dir, WEB_CONTENT_DIRS)?;

    let mut files = Vec::new();
    list_files(&game_dir, &game_dir, &mut files)?;
    files.sort();
    let manifest = serde_json::json!({
        "name": config.name,
        "engine": engine_version,
        "files": files,
    });
    fs::write(
        game_dir.join("files.json"),
        serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("Failed to write files.json: {e}"))?;

    println!();
    println!(
        "  Web build ready: dist/{dist_name} ({:.1} MB, {} game files)",
        total_size as f64 / (1024.0 * 1024.0),
        files.len()
    );
    println!("  Serve it with any static web server, for example:");
    println!("    python3 -m http.server -d dist/{dist_name} 8000");
    println!("  then open http://localhost:8000/ in a browser with WebGPU.");
    Ok(dist_dir)
}

/// The folder name for a game: its name in lowercase, with spaces as `-` and
/// anything else a folder name shouldn't hold dropped ("Peg Orchard" becomes
/// `peg-orchard`). The page still shows the real name.
fn folder_name(name: &str) -> String {
    let mut folder = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
            folder.push(c.to_ascii_lowercase());
        } else if c.is_whitespace() && !folder.ends_with('-') {
            folder.push('-');
        }
    }
    folder
        .trim_start_matches(|c: char| !c.is_ascii_alphanumeric())
        .to_string()
}

/// Every file under `dir`, as `/`-separated paths relative to `root`.
fn list_files(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| format!("Failed to read {}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            list_files(root, &path, out)?;
        } else {
            let relative = path.strip_prefix(root).map_err(|e| e.to_string())?;
            let parts: Vec<_> = relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect();
            out.push(parts.join("/"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::folder_name;

    #[test]
    fn folder_names_come_from_game_names() {
        assert_eq!(folder_name("Peg Orchard"), "peg-orchard");
        assert_eq!(
            folder_name("The Clockmaker's Rooms"),
            "the-clockmakers-rooms"
        );
        assert_eq!(folder_name("  ../Lamp   Lanes 2 "), "lamp-lanes-2");
        assert_eq!(folder_name("my-game_1.2"), "my-game_1.2");
        assert_eq!(folder_name("???"), "");
    }
}
