mod bench;
mod capture_scheduler;
mod clipboard;
mod ime_plugin;
mod layout;
mod microphone;
mod move_timing;
mod practical_plugins;
mod server;
mod web_ui;

use anyhow::Result;
use clap::{Parser, Subcommand};
use omnidesk_core::{SecurityGuard, DEFAULT_INITIAL_PASSWORD};
use serde_json::json;
use std::net::SocketAddr;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "omnidesk",
    version,
    about = "OmniDesk: Cross-OS Multi-Monitor Remote Desktop Engine"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Start the multi-monitor remote desktop daemon and Web Studio
    Serve {
        #[arg(long, default_value = "0.0.0.0:9870")]
        bind: SocketAddr,
        #[arg(long, default_value_t = 60)]
        fps: u32,
        #[arg(long)]
        plugin_dir: Option<PathBuf>,
        #[arg(long)]
        security_config: Option<PathBuf>,
        #[arg(long)]
        allow_ip: Vec<String>,
        #[arg(long)]
        password: Option<String>,
        #[arg(long)]
        synthetic: bool,
    },
    /// View or update Password, TOTP secret, and Trusted Device IPs
    Auth {
        #[arg(long)]
        security_config: Option<PathBuf>,
        #[arg(long)]
        allow_ip: Vec<String>,
        #[arg(long)]
        set_password: Option<String>,
        #[arg(long)]
        rotate_secret: bool,
    },
    /// Run live multi-monitor performance benchmarks
    Bench {
        #[arg(long, default_value_t = 30)]
        iterations: usize,
        #[arg(long)]
        synthetic: bool,
    },
    /// Run as a standard stdio MCP Server
    Mcp {
        #[arg(long)]
        plugin_dir: Option<PathBuf>,
        #[arg(long)]
        synthetic: bool,
    },
}

fn main() -> Result<()> {
    #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
    if layout::guardian::requested() {
        return layout::guardian::run(omnidesk_platform::window_manager::LayoutConnection::live_monitors);
    }
    run()
}

#[tokio::main]
async fn run() -> Result<()> {
    // RSI Round 4: Cap codec Rayon pool to 6 nimble worker threads so work-stealing barriers never
    // stall behind straggler threads when the host runs 40-thread ML/RL training workloads!
    let codec_threads = std::thread::available_parallelism()
        .map(|n| (n.get() / 4).clamp(2, 6))
        .unwrap_or(4);
    let _ = rayon::ThreadPoolBuilder::new()
        .num_threads(codec_threads)
        .thread_name(|idx| format!("omnidesk-simd-{idx}"))
        .build_global();

    let cli = Cli::parse();

    match cli.command.unwrap_or(Commands::Serve {
        bind: "0.0.0.0:9870".parse().unwrap(),
        fps: 60,
        plugin_dir: None,
        security_config: None,
        allow_ip: vec![],
        password: None,
        synthetic: false,
    }) {
        Commands::Serve {
            bind,
            fps,
            plugin_dir,
            security_config,
            allow_ip,
            password,
            synthetic,
        } => {
            init_logging(false);
            let state = server::build_app_state(
                synthetic,
                fps,
                plugin_dir.as_deref(),
                security_config.as_deref(),
            )?;
            if let Some(pw) = password {
                state.security.update_password(&pw)?;
            }
            for cidr in allow_ip {
                state.security.manual_add_ip(&cidr)?;
            }
            #[cfg(target_os = "linux")]
            if !synthetic {
                state.practical.curtain.recover_if_configured().await;
            }
            server::run_http_server(state, bind).await?;
        }
        Commands::Auth {
            security_config,
            allow_ip,
            set_password,
            rotate_secret,
        } => {
            let sec_path = security_config
                .unwrap_or_else(|| practical_plugins::resolve_config_file_path("omnidesk_security.json"));
            let guard = SecurityGuard::load_or_create(&sec_path)?;
            if let Some(pw) = set_password {
                guard.update_password(&pw)?;
            }
            if rotate_secret {
                guard.rotate_totp_secret()?;
            }
            for cidr in allow_ip {
                guard.manual_add_ip(&cidr)?;
            }
            let cfg = guard.config_snapshot();
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "totp_enabled": cfg.totp_enabled,
                    "is_default_password": cfg.is_default_password,
                    "default_password_hint": if cfg.is_default_password { Some(DEFAULT_INITIAL_PASSWORD) } else { None },
                    "totp_secret_base32": cfg.totp_secret_base32,
                    "otpauth_uri": guard.otpauth_uri(),
                    "current_6digit_code": guard.current_totp_code(),
                    "total_trusted_devices": cfg.trusted_devices.len(),
                    "trusted_devices": cfg.trusted_devices,
                }))?
            );
        }
        Commands::Bench {
            iterations,
            synthetic,
        } => {
            init_logging(false);
            let report = bench::run_live_benchmark(synthetic, iterations).await?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Commands::Mcp {
            plugin_dir,
            synthetic,
        } => {
            init_logging(true);
            let state = server::build_app_state(synthetic, 30, plugin_dir.as_deref(), None)?;
            omnidesk_ai::run_mcp_stdio(state.mcp_ctx).await?;
        }
    }

    Ok(())
}

fn init_logging(stderr_only: bool) {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    if stderr_only {
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_writer(std::io::stderr)
            .init();
    } else {
        tracing_subscriber::fmt().with_env_filter(filter).init();
    }
}
