mod client;
mod commands;
mod config;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "att-gateway", about = "Manage AT&T BGW320-505 residential gateway")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Save gateway host and password to config
    Config {
        #[arg(short = 'H', long)]
        host: String,
        #[arg(short, long)]
        password: String,
    },

    /// Show gateway status (no auth required)
    Status,

    /// IP Passthrough commands
    Passthrough {
        #[command(subcommand)]
        action: PassthroughAction,
    },

    /// Restart commands
    Restart {
        #[command(subcommand)]
        target: RestartTarget,
    },
}

#[derive(Subcommand)]
enum PassthroughAction {
    /// Show current passthrough configuration
    Show,

    /// Configure passthrough
    Set {
        /// Allocation mode: passthrough, off, default-server
        #[arg(long)]
        mode: String,

        /// Passthrough mode: dhcps-fixed, dhcps-dynamic, manual
        #[arg(long)]
        passthrough_mode: Option<String>,

        /// MAC address of passthrough device
        #[arg(long)]
        mac: Option<String>,
    },

    /// Toggle passthrough off then back on (common fix operation)
    Toggle {
        /// MAC address override (uses configured MAC if not specified)
        #[arg(long)]
        mac: Option<String>,
    },
}

#[derive(Subcommand)]
enum RestartTarget {
    /// Restart broadband connection only
    Broadband,

    /// Full device reboot (takes 2-3 minutes)
    Device,
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::Config { host, password } => {
            config::save(&host, &password)?;
            eprintln!("Config saved.");
        }

        Command::Status => {
            let cfg = config::load()?;
            let client = client::GatewayClient::new(&cfg.host)?;
            commands::status::run(&client)?;
        }

        Command::Passthrough { action } => {
            let cfg = config::load()?;
            let client = client::GatewayClient::new(&cfg.host)?;
            client.login(&cfg.password)?;

            match action {
                PassthroughAction::Show => {
                    commands::passthrough::show(&client)?;
                }
                PassthroughAction::Set { mode, passthrough_mode, mac } => {
                    commands::passthrough::set(
                        &client,
                        &mode,
                        passthrough_mode.as_deref(),
                        mac.as_deref(),
                    )?;
                }
                PassthroughAction::Toggle { mac } => {
                    commands::passthrough::toggle(&client, mac.as_deref())?;
                }
            }
        }

        Command::Restart { target } => {
            let cfg = config::load()?;
            let client = client::GatewayClient::new(&cfg.host)?;
            client.login(&cfg.password)?;

            match target {
                RestartTarget::Broadband => {
                    commands::restart::broadband(&client)?;
                }
                RestartTarget::Device => {
                    commands::restart::device(&client)?;
                }
            }
        }
    }

    Ok(())
}
