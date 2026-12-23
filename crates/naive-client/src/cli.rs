use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(name = "naive", version, about = "nAIVE - The AI-Native Game Engine")]
pub struct CliArgs {
    /// Subcommand (init, run, test, build, publish)
    #[command(subcommand)]
    pub command: Option<Command>,

    /// Path to the scene YAML file
    #[arg(long)]
    pub scene: Option<String>,

    /// Path to the render pipeline YAML file
    #[arg(long)]
    pub pipeline: Option<String>,

    /// Path to the game project root directory
    #[arg(long, default_value = "project")]
    pub project: String,

    /// Path to the command socket (Unix) or named pipe (Windows) for external control
    #[cfg_attr(not(windows), arg(long, default_value = "/tmp/naive-runtime.sock"))]
    #[cfg_attr(windows, arg(long, default_value = r"\\.\pipe\naive-runtime"))]
    pub socket: String,

    /// Show the render debug HUD on startup
    #[arg(long, global = true)]
    pub hud: bool,

    /// Editor mode (set internally by `naive edit`)
    #[arg(skip)]
    pub editor_mode: bool,

    /// Do not write `assets/audio/collision.wav` or
    /// `assets/audio/cosmic_ambient.wav` on start. The same opt-out is
    /// `audio.generate_default_sounds: false` in `naive.yaml`.
    #[arg(long, global = true)]
    pub no_default_sounds: bool,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Create a new nAIVE game project
    Init {
        /// Project name (becomes directory name)
        name: String,
    },
    /// Run the game (reads naive.yaml in current directory)
    Run {
        /// Override the scene to load
        #[arg(long)]
        scene: Option<String>,
        /// Record the input of this run to a file (.nrec), written when the
        /// window closes; replay it with `naive replay` or --replay
        #[arg(long, conflicts_with = "replay")]
        record: Option<std::path::PathBuf>,
        /// Replay a recording in the window from a fresh start of its scene
        #[arg(long)]
        replay: Option<std::path::PathBuf>,
    },
    /// Run automated Lua test scripts
    Test {
        /// Specific test file (or runs all from naive.yaml)
        test_file: Option<String>,
        /// Hard deadline for the complete suite, including discovery (1-300 seconds).
        #[arg(long, default_value_t = naive_core::command::DEFAULT_TEST_TIMEOUT_SECONDS, value_parser = parse_test_timeout)]
        timeout_seconds: u32,
    },
    /// Replay an input recording headless and report whether every frame
    /// matched it, where it diverged, and which project files changed since
    Replay {
        /// The recording (.nrec), e.g. recordings/bug.nrec
        file: String,
        /// Stop after this frame
        #[arg(long)]
        to: Option<u64>,
        /// Print the report as JSON
        #[arg(long)]
        json: bool,
        /// Include the input trace of these frames: FROM or FROM:TO
        #[arg(long, value_parser = parse_frame_range)]
        trace: Option<(u64, u64)>,
        /// Give up after this many seconds
        #[arg(long, default_value_t = 300)]
        timeout_seconds: u64,
    },
    #[command(name = "__test-worker", hide = true)]
    TestWorker {
        #[arg(long)]
        request: std::path::PathBuf,
        #[arg(long)]
        result: std::path::PathBuf,
    },
    /// Bundle game for standalone distribution
    Build {
        /// Platform to build for: the one you are running on (the bundle
        /// contains this engine binary, so there is no cross-compiling), or
        /// `web` for a static website that plays the game in a browser.
        #[arg(long)]
        target: Option<String>,
    },
    /// Publish to nAIVE world server
    Publish,
    /// Submit dev.log as a GitHub issue for engine feedback
    SubmitLog,
    /// Run a built-in engine demo
    Demo {
        /// Demo number or name (omit for interactive selection)
        selector: Option<String>,
    },
    /// List and run built-in engine demos
    Demos {
        /// Demo number or name (omit for interactive selection)
        selector: Option<String>,
    },
    /// Open the AI-powered scene editor
    Edit {
        /// Scene file to edit (creates default scene if omitted)
        #[arg(long)]
        scene: Option<String>,
    },
    /// Beautify a scene: export geometry → generate Gaussian Splat → import
    Beautify {
        /// Scene file to beautify
        #[arg(long)]
        scene: Option<String>,
        /// Style prompt (e.g., "photorealistic", "stylized anime")
        #[arg(long)]
        style: Option<String>,
        /// Output PLY path (relative to project root)
        #[arg(long)]
        output: Option<String>,
        /// Use mock backend (copy existing PLY instead of calling API)
        #[arg(long)]
        mock: Option<String>,
    },
}

fn parse_test_timeout(value: &str) -> Result<u32, String> {
    let seconds = value.parse::<u32>().map_err(|error| error.to_string())?;
    naive_core::command::TestTimeoutSeconds::try_from(seconds).map(u32::from)
}

/// A frame or an inclusive range of frames: `812` or `800:830`.
fn parse_frame_range(text: &str) -> Result<(u64, u64), String> {
    let number = |part: &str| {
        part.trim()
            .parse::<u64>()
            .map_err(|_| format!("'{part}' is not a frame number"))
    };
    match text.split_once(':') {
        Some((from, to)) => {
            let (from, to) = (number(from)?, number(to)?);
            if from > to {
                return Err(format!("{from} comes after {to}"));
            }
            Ok((from, to))
        }
        None => number(text).map(|frame| (frame, frame)),
    }
}
