// Re-export shared modules so client files can use `crate::components`, `crate::scene`, etc.
pub use naive_core::animation;
pub use naive_core::events;
pub use naive_core::scene;
pub use naive_core::transform;
pub use naive_core::tween;
pub use naive_sim::components;

#[cfg(test)]
mod lifecycle_parity_tests;

pub mod anim_system;
pub mod audio;
pub mod audio_gen;
#[cfg(not(target_arch = "wasm32"))]
pub mod beautify;
pub mod build;
pub mod camera;
pub mod capture;
pub mod cli;
pub mod command;
pub mod culling;
pub mod debug_draw;
pub mod demos;
#[cfg(not(target_arch = "wasm32"))]
pub mod dev_log;
pub mod editor_camera;
pub mod engine;
pub mod font;
pub mod gpu_timer;
pub mod init;
pub use naive_sim::input;
pub mod material;
pub mod mesh;
pub mod particles;
pub use naive_sim::physics;
pub mod pipeline;
pub mod project_config;
pub use naive_sim::project_path;
pub use naive_sim::replay;
pub mod publish;
pub mod reflect;
pub mod renderer;
pub mod scene_snapshot;
pub mod scripting;
pub mod shader;
pub mod shadows;
pub mod sim;
pub mod sky;
pub mod splat;
pub mod swarm;
pub mod swarm_api;
pub mod test_execution;
pub mod test_runner;
pub mod texture_cache;
pub mod ui;
pub mod watcher;
pub mod world;
