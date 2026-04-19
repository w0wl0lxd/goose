//! Main entry point for the Goose server (goosed)

use clap::Parser;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use vetanvil_goose::{Config, Goose, Server};

/// Goose AI Agent Server
#[derive(Parser, Debug)]
#[command(name = "goosed")]
#[command(about = "VetAnvil Goose AI Agent Server")]
struct Args {
    /// Configuration file path
    #[arg(short, long, value_name = "FILE")]
    config: Option<std::path::PathBuf>,

    /// Server bind address
    #[arg(short, long, default_value = "0.0.0.0")]
    bind: String,

    /// Server port
    #[arg(short, long, default_value_t = 3007)]
    port: u16,

    /// LLM provider
    #[arg(long, default_value = "anthropic")]
    provider: String,

    /// API key for provider
    #[arg(long, env = "ANTHROPIC_API_KEY")]
    api_key: Option<String>,

    /// Model to use
    #[arg(long)]
    model: Option<String>,

    /// Enable debug logging
    #[arg(long)]
    debug: bool,

    /// Test configuration and exit
    #[arg(long)]
    test: bool,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = Args::parse();

    // Initialize logging
    let log_level = if args.debug { "debug" } else { "info" };
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                format!("vetanvil_goose={},tower_http=debug", log_level).into()
            }),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    // Load configuration
    let mut config = if let Some(config_path) = args.config {
        Config::from_file(config_path)?
    } else {
        Config::from_env().unwrap_or_default()
    };

    // Override with command line args
    config.server.bind = args.bind;
    config.server.port = args.port;
    config.provider.name = args.provider;

    if let Some(api_key) = args.api_key {
        config.provider.api_key = Some(api_key);
    }

    if let Some(model) = args.model {
        config.provider.model = Some(model);
    }

    // Validate configuration
    if config.provider.api_key.is_none() {
        anyhow::bail!(
            "API key is required. Set ANTHROPIC_API_KEY environment variable or use --api-key flag."
        );
    }

    // Test mode: validate and exit
    if args.test {
        tracing::info!("Configuration validated successfully");
        println!("Configuration:");
        println!("  Bind: {}:{}", config.server.bind, config.server.port);
        println!("  Provider: {}", config.provider.name);
        println!("  Model: {:?}", config.provider.model);
        println!("  Extensions: {:?}", config.extensions.builtin);
        println!("  Sandbox enabled: {}", config.sandbox.enabled);
        return Ok(());
    }

    // Create Goose instance
    let goose = Goose::new(config.clone())?;

    // Create and run server
    let server = Server::new(goose, config)?;

    tracing::info!("VetAnvil Goose Server starting...");

    // Handle shutdown gracefully
    let shutdown = tokio::spawn(async move {
        tokio::signal::ctrl_c()
            .await
            .expect("Failed to install CTRL+C handler");
        tracing::info!("Shutdown signal received");
    });

    // Run server and wait for shutdown
    tokio::select! {
        result = server.run() => {
            result?;
        }
        _ = shutdown => {
            tracing::info!("Server shutting down gracefully");
        }
    }

    Ok(())
}
