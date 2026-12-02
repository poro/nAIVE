//! nAIVE in the browser.
//!
//! The page fetches a game's files, hands each one to [`add_file`], then calls
//! [`run_game`]. The engine is the same `naive-client` engine the desktop
//! runs: scenes, Lua, physics and rendering, drawn through WebGPU on the
//! page's `<canvas id="naive-canvas">` (or a new canvas if there is none).
//! Shaders must be precompiled to WGSL, as `naive build` does, because the
//! Slang compiler doesn't run in the browser.

#![cfg(target_arch = "wasm32")]

use std::path::Path;

use wasm_bindgen::prelude::*;

/// Where the game's files live in the engine's view of the browser.
const GAME_ROOT: &str = "/game";

#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
    // The engine logs through `tracing`; with no subscriber, tracing's `log`
    // feature forwards each event here.
    let _ = console_log::init_with_level(log::Level::Info);
    log::info!("nAIVE web v{} booted", env!("CARGO_PKG_VERSION"));
}

#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Add one of the game's files: its path relative to the game's root (where
/// `naive.yaml` is) and its contents.
#[wasm_bindgen]
pub fn add_file(path: String, bytes: Vec<u8>) {
    naive_core::files::install(Path::new(GAME_ROOT), vec![(path, bytes)]);
}

/// Start the game. `scene` and `pipeline` default to the ones `naive.yaml`
/// names. Returns once the engine is running; it keeps running on the page's
/// animation frames.
#[wasm_bindgen]
pub fn run_game(scene: Option<String>, pipeline: Option<String>) -> Result<(), JsValue> {
    use naive_client::project_config;
    use winit::platform::web::EventLoopExtWebSys;

    let root = Path::new(GAME_ROOT);
    let config_path = root.join("naive.yaml");
    let mut args = match project_config::load_config(&config_path) {
        Ok(config) => project_config::to_cli_args(&config, root, ""),
        Err(error) => {
            return Err(JsValue::from_str(&format!(
                "cannot read the game's naive.yaml: {error:?}"
            )))
        }
    };
    if scene.is_some() {
        args.scene = scene;
    }
    if pipeline.is_some() {
        args.pipeline = pipeline;
    }
    if args.scene.is_none() {
        return Err(JsValue::from_str("naive.yaml names no default_scene"));
    }

    let event_loop = winit::event_loop::EventLoop::new()
        .map_err(|error| JsValue::from_str(&format!("cannot start the event loop: {error}")))?;
    // Wait, not Poll: the engine asks for the next frame after each one, so the
    // browser's animation frames drive the loop. Poll would keep the page's
    // main thread busy between frames. The GPU, which starts in the
    // background, asks for a redraw when it's ready, which wakes the loop.
    event_loop.set_control_flow(winit::event_loop::ControlFlow::Wait);
    event_loop.spawn_app(naive_client::engine::Engine::new(args));
    Ok(())
}
