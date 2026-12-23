//! The nAIVE command-line program. The `naive` and `naive-runtime` binaries
//! are the same program under two names; both call [`run`].

use clap::parser::ValueSource;
use clap::{CommandFactory, FromArgMatches};
use naive_client::cli::CliArgs;

/// Parse the command line and run the requested subcommand.
pub fn run() {
    let matches = CliArgs::command().get_matches();
    let args = CliArgs::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
    let logs = tracing_subscriber::fmt().with_env_filter(
        tracing_subscriber::EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
    );
    // `naive replay` prints its report on stdout, for tools to parse.
    if matches!(
        args.command,
        Some(naive_client::cli::Command::Replay { .. })
    ) {
        logs.with_writer(std::io::stderr).init();
    } else {
        logs.init();
    }
    let given = |id: &str| matches.value_source(id) == Some(ValueSource::CommandLine);
    tracing::info!("nAIVE runtime v{}", env!("CARGO_PKG_VERSION"));

    // A player shipped in a game bundle runs that game when started without a
    // subcommand or --project, as it is when the app is opened.
    if args.command.is_none() && !given("project") {
        if let Some(game) = naive_client::build::bundled_game_dir() {
            run_bundled_game(&game, &args, given("socket"));
            return;
        }
    }

    match &args.command {
        // naive init <name>
        Some(naive_client::cli::Command::Init { name }) => {
            if let Err(e) = naive_client::init::create_project(name) {
                eprintln!("Error: {}", e);
                std::process::exit(1);
            }
        }

        // naive run [--scene X]
        Some(naive_client::cli::Command::Run {
            scene,
            record,
            replay,
        }) => {
            let hud = args.hud;
            let cwd = std::env::current_dir().expect("Failed to get current directory");
            let startup = match (record, replay) {
                (Some(path), _) => Some(naive_client::engine::replay::StartupTape::Record(
                    cwd.join(path),
                )),
                (None, Some(path)) => Some(naive_client::engine::replay::StartupTape::Replay(
                    cwd.join(path),
                )),
                (None, None) => None,
            };
            let args = match naive_client::project_config::find_config(&cwd) {
                Some(config_path) => {
                    let project_root = config_path.parent().unwrap();
                    let config = match naive_client::project_config::load_config(&config_path) {
                        Ok(c) => c,
                        Err(e) => {
                            eprintln!("Error: {}", e);
                            std::process::exit(1);
                        }
                    };
                    tracing::info!("Loaded project: {} v{}", config.name, config.version);
                    let mut cli_args = naive_client::project_config::to_cli_args(
                        &config,
                        project_root,
                        &args.socket,
                    );
                    // CLI scene override takes priority
                    if scene.is_some() {
                        cli_args.scene = scene.clone();
                    }
                    cli_args.hud = hud;
                    cli_args.no_default_sounds = args.no_default_sounds;
                    cli_args
                }
                None => {
                    eprintln!("Error: No naive.yaml found in current directory or parents.");
                    eprintln!("  Run `naive init <name>` to create a new project,");
                    eprintln!("  or use `naive-runtime --project <path> --scene <scene>` for legacy mode.");
                    std::process::exit(1);
                }
            };
            run_engine_with(args, startup);
        }

        // The same bounded subprocess protocol is used by CLI and editor tests.
        Some(naive_client::cli::Command::Test {
            test_file,
            timeout_seconds,
        }) => {
            let cwd = std::env::current_dir().expect("Failed to get current directory");
            let root = naive_client::project_config::find_config(&cwd)
                .and_then(|path| path.parent().map(std::path::Path::to_path_buf))
                .unwrap_or_else(|| std::path::PathBuf::from(&args.project));
            let outcome = std::env::current_exe()
                .map_err(|error| error.to_string())
                .and_then(|executable| {
                    naive_client::test_execution::run_isolated_tests(
                        &executable,
                        &root,
                        test_file.as_deref(),
                        naive_core::command::TestTimeoutSeconds::try_from(*timeout_seconds)?,
                        &std::sync::atomic::AtomicBool::new(false),
                    )
                });
            match outcome {
                Ok(report) => {
                    print_test_report(&report, test_file.is_some());
                    if report.failed > 0 {
                        std::process::exit(1);
                    }
                }
                Err(error) => {
                    eprintln!("Error: {error}");
                    std::process::exit(1);
                }
            }
        }
        // naive replay <file> [--to N] [--json]
        Some(naive_client::cli::Command::Replay {
            file,
            to,
            json,
            trace,
            timeout_seconds,
        }) => {
            let cwd = std::env::current_dir().expect("Failed to get current directory");
            let root = naive_client::project_config::find_config(&cwd)
                .and_then(|path| path.parent().map(std::path::Path::to_path_buf))
                .unwrap_or_else(|| std::path::PathBuf::from(&args.project));
            let outcome = naive_client::test_runner::replay_file(
                &root,
                std::path::Path::new(file),
                *to,
                *trace,
                std::time::Duration::from_secs(*timeout_seconds),
            );
            match outcome {
                Ok(report) if *json => println!(
                    "{}",
                    serde_json::to_string_pretty(&report).expect("reports serialize")
                ),
                Ok(report) => {
                    println!("{}", report.summary());
                    for frame in &report.trace {
                        for line in &frame.summary {
                            println!("frame {}: {line}", frame.frame);
                        }
                    }
                }
                Err(error) => {
                    eprintln!("Error: {error}");
                    std::process::exit(1);
                }
            }
        }

        Some(naive_client::cli::Command::TestWorker { request, result }) => {
            if let Err(error) = naive_client::test_execution::run_worker(request, result) {
                eprintln!("Test worker failed: {error}");
                std::process::exit(1);
            }
        }

        // naive build [--target X]
        Some(naive_client::cli::Command::Build { target }) => {
            let cwd = std::env::current_dir().expect("Failed to get current directory");
            let config_path = match naive_client::project_config::find_config(&cwd) {
                Some(p) => p,
                None => {
                    eprintln!("Error: No naive.yaml found. Run from a project directory.");
                    std::process::exit(1);
                }
            };
            let project_root = config_path.parent().unwrap();
            let config = match naive_client::project_config::load_config(&config_path) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("Error: {}", e);
                    std::process::exit(1);
                }
            };
            if let Err(e) =
                naive_client::build::bundle_project(&config, project_root, target.as_deref())
            {
                eprintln!("Error: {}", e);
                std::process::exit(1);
            }
        }

        // naive publish
        Some(naive_client::cli::Command::Publish) => {
            let cwd = std::env::current_dir().expect("Failed to get current directory");
            let config_path = match naive_client::project_config::find_config(&cwd) {
                Some(p) => p,
                None => {
                    eprintln!("Error: No naive.yaml found. Run from a project directory.");
                    std::process::exit(1);
                }
            };
            let config = match naive_client::project_config::load_config(&config_path) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("Error: {}", e);
                    std::process::exit(1);
                }
            };
            if let Err(e) = naive_client::publish::publish_project(&config) {
                eprintln!("Note: {}", e);
                std::process::exit(1);
            }
        }

        // naive submit-log
        Some(naive_client::cli::Command::SubmitLog) => {
            let cwd = std::env::current_dir().expect("Failed to get current directory");
            let config_path = match naive_client::project_config::find_config(&cwd) {
                Some(p) => p,
                None => {
                    eprintln!("Error: No naive.yaml found. Run from a project directory.");
                    std::process::exit(1);
                }
            };
            let project_root = config_path.parent().unwrap();
            let config = match naive_client::project_config::load_config(&config_path) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("Error: {}", e);
                    std::process::exit(1);
                }
            };
            if let Err(e) = naive_client::dev_log::submit_dev_log(&config, project_root) {
                eprintln!("Error: {}", e);
                std::process::exit(1);
            }
        }

        // naive edit [--scene X]
        Some(naive_client::cli::Command::Edit { scene }) => {
            let cwd = std::env::current_dir().expect("Failed to get current directory");
            let mut args = match naive_client::project_config::find_config(&cwd) {
                Some(config_path) => {
                    let project_root = config_path.parent().unwrap();
                    let config = match naive_client::project_config::load_config(&config_path) {
                        Ok(c) => c,
                        Err(e) => {
                            eprintln!("Error: {}", e);
                            std::process::exit(1);
                        }
                    };
                    tracing::info!("Loaded project: {} v{}", config.name, config.version);
                    let mut cli_args = naive_client::project_config::to_cli_args(
                        &config,
                        project_root,
                        &args.socket,
                    );
                    // In edit mode, only use --scene flag, not project default_scene.
                    // A blank canvas is the default when no --scene is given.
                    cli_args.scene = scene.clone();
                    cli_args.no_default_sounds = args.no_default_sounds;
                    cli_args
                }
                None => {
                    eprintln!("Error: No naive.yaml found in current directory or parents.");
                    eprintln!("  Run `naive init <name>` to create a new project.");
                    std::process::exit(1);
                }
            };
            args.editor_mode = true;
            args.hud = false; // Editor has its own overlay
            run_engine(args);
        }

        // naive beautify [--scene X] [--style Y] [--output Z] [--mock P]
        Some(naive_client::cli::Command::Beautify {
            scene,
            style,
            output,
            mock,
        }) => {
            let cwd = std::env::current_dir().expect("Failed to get current directory");
            let project_root = naive_client::project_config::find_config(&cwd)
                .and_then(|p| p.parent().map(|pp| pp.to_path_buf()))
                .unwrap_or(cwd);

            // Load .env if present
            let env_path = project_root.join(".env");
            if env_path.exists() {
                if let Ok(contents) = std::fs::read_to_string(&env_path) {
                    for line in contents.lines() {
                        let line = line.trim();
                        if line.is_empty() || line.starts_with('#') {
                            continue;
                        }
                        if let Some((key, value)) = line.split_once('=') {
                            std::env::set_var(key.trim(), value.trim());
                        }
                    }
                }
            }

            // Load scene
            let scene_path = scene.clone().unwrap_or_else(|| {
                let config_path = project_root.join("naive.yaml");
                if config_path.exists() {
                    if let Ok(config) = naive_client::project_config::load_config(&config_path) {
                        if let Some(s) = config.default_scene {
                            return s;
                        }
                    }
                }
                "scenes/main.yaml".to_string()
            });

            let full_scene_path = project_root.join(&scene_path);
            let scene_yaml = match std::fs::read_to_string(&full_scene_path) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!(
                        "Failed to read scene '{}': {}",
                        full_scene_path.display(),
                        e
                    );
                    return;
                }
            };
            let scene: naive_client::scene::SceneFile =
                match naive_client::scene::parse_scene(&scene_yaml) {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("Failed to parse scene: {}", e);
                        return;
                    }
                };

            // Build config
            let mut config = naive_client::beautify::config_from_env();
            if let Some(s) = style {
                config.style_prompt = Some(s.clone());
            }
            if let Some(o) = output {
                config.output_ply = o.clone();
            }
            if let Some(mock_path) = mock {
                config.backend = naive_client::beautify::BeautifyBackend::Mock {
                    ply_path: std::path::PathBuf::from(mock_path),
                };
            }

            println!("Beautifying scene: {}", scene_path);
            println!(
                "Style: {}",
                config.style_prompt.as_deref().unwrap_or("photorealistic")
            );
            println!("Output: {}", config.output_ply);

            match naive_client::beautify::beautify_scene(&project_root, &scene, &config) {
                Ok(result) => {
                    println!("Beautification complete!");
                    println!("PLY saved to: {}", result.ply_path.display());
                    if let Some(count) = result.splat_count {
                        println!("Gaussian count: {}", count);
                    }
                    println!("Backend: {}", result.backend_name);
                }
                Err(e) => {
                    eprintln!("Beautification failed: {}", e);
                }
            }
        }

        // naive demo [selector] / naive demos [selector]
        Some(naive_client::cli::Command::Demo { selector })
        | Some(naive_client::cli::Command::Demos { selector }) => {
            match naive_client::demos::run_demo(selector.as_deref()) {
                Some(demo_args) => {
                    run_engine(demo_args);
                }
                None => {
                    // User quit the menu
                }
            }
        }

        // No subcommand: auto-detect or legacy mode
        None => {
            let cwd = std::env::current_dir().expect("Failed to get current directory");

            if let Some(config_path) = naive_client::project_config::find_config(&cwd) {
                if args.scene.is_none() && args.project == "project" {
                    let project_root = config_path.parent().unwrap();
                    let config = match naive_client::project_config::load_config(&config_path) {
                        Ok(c) => c,
                        Err(e) => {
                            eprintln!("Warning: Found naive.yaml but failed to parse: {}", e);
                            eprintln!("Falling back to legacy mode.");
                            tracing::info!("Project root: {}", args.project);
                            run_engine(args);
                            return;
                        }
                    };
                    tracing::info!("Auto-detected project: {} v{}", config.name, config.version);
                    let mut cli_args = naive_client::project_config::to_cli_args(
                        &config,
                        project_root,
                        &args.socket,
                    );
                    cli_args.hud = args.hud;
                    cli_args.no_default_sounds = args.no_default_sounds;
                    run_engine(cli_args);
                    return;
                }
            }

            tracing::info!("Project root: {}", args.project);
            run_engine(args);
        }
    }
}

/// Run the game a bundle was shipped with. It has no command socket unless
/// --socket was given: a shipped game should not accept commands.
fn run_bundled_game(game: &std::path::Path, args: &CliArgs, socket_given: bool) {
    let config = match naive_client::project_config::load_config(&game.join("naive.yaml")) {
        Ok(config) => config,
        Err(e) => {
            eprintln!("Error: {}", e);
            std::process::exit(1);
        }
    };
    tracing::info!("Bundled game: {} v{}", config.name, config.version);
    let socket = if socket_given {
        args.socket.clone()
    } else {
        String::new()
    };
    let mut cli_args = naive_client::project_config::to_cli_args(&config, game, &socket);
    if args.scene.is_some() {
        cli_args.scene = args.scene.clone();
    }
    cli_args.hud = args.hud;
    cli_args.no_default_sounds = args.no_default_sounds;
    run_engine(cli_args);
}

fn print_test_report(report: &naive_client::test_execution::TestSuiteReport, explicit: bool) {
    print!("{}", report.output);
    if explicit {
        println!("Running {} tests...", report.tests.len());
    } else {
        println!("Running {} test file(s)...\n", report.files);
    }
    let mut current_file = "";
    for test in &report.tests {
        if !explicit && current_file != test.file {
            println!("--- {} ---", test.file);
            current_file = &test.file;
        }
        let result = &test.result;
        println!(
            "  {} {} ({:.1}s game time)",
            if result.passed { "OK" } else { "FAIL" },
            result.name,
            result.game_time
        );
        if let Some(error) = &result.error {
            println!("    Error: {error}");
        }
    }
    if explicit && report.failed == 0 {
        println!("\nAll {} tests passed.", report.passed);
    } else if explicit {
        println!("\n{} passed, {} failed.", report.passed, report.failed);
    } else {
        println!(
            "\n{} passed, {} failed across {} files.",
            report.passed, report.failed, report.files
        );
    }
}

fn run_engine(args: CliArgs) {
    run_engine_with(args, None);
}

/// Run the engine, recording or replaying from the first frame if asked.
fn run_engine_with(args: CliArgs, startup: Option<naive_client::engine::replay::StartupTape>) {
    let event_loop = winit::event_loop::EventLoop::new().expect("Failed to create event loop");
    event_loop.set_control_flow(winit::event_loop::ControlFlow::Poll);

    let mut engine = naive_client::engine::Engine::new(args);
    engine.startup_tape = startup;

    event_loop.run_app(&mut engine).expect("Event loop error");
}
