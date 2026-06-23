mod client;
mod commands;
mod config;
#[cfg(test)]
mod test_support;

#[cfg(not(test))]
use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "att-gateway",
    about = "Manage AT&T BGW320-505 residential gateway"
)]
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

#[cfg(not(test))]
fn main() -> Result<()> {
    let cli = Cli::parse();
    dispatch(cli)
}

fn dispatch(cli: Cli) -> anyhow::Result<()> {
    match cli.command {
        Command::Config { host, password } => save_config_command(&host, &password),
        Command::Status => run_status_command(),
        Command::Passthrough { action } => run_passthrough_command(action),
        Command::Restart { target } => run_restart_command(target),
    }
}

fn save_config_command(host: &str, password: &str) -> anyhow::Result<()> {
    config::save(host, password)?;
    eprintln!("Config saved.");
    Ok(())
}

fn run_status_command() -> anyhow::Result<()> {
    let cfg = config::load()?;
    let client = client::GatewayClient::new(&cfg.host)?;
    commands::status::run(&client)
}

fn authenticated_client() -> anyhow::Result<client::GatewayClient> {
    let cfg = config::load()?;
    let client = client::GatewayClient::new(&cfg.host)?;
    client.login(&cfg.password)?;
    Ok(client)
}

fn run_passthrough_command(action: PassthroughAction) -> anyhow::Result<()> {
    let client = authenticated_client()?;
    match action {
        PassthroughAction::Show => commands::passthrough::show(&client),
        PassthroughAction::Set {
            mode,
            passthrough_mode,
            mac,
        } => {
            commands::passthrough::set(&client, &mode, passthrough_mode.as_deref(), mac.as_deref())
        }
        PassthroughAction::Toggle { mac } => commands::passthrough::toggle(&client, mac.as_deref()),
    }
}

fn run_restart_command(target: RestartTarget) -> anyhow::Result<()> {
    let client = authenticated_client()?;
    match target {
        RestartTarget::Broadband => commands::restart::broadband(&client),
        RestartTarget::Device => commands::restart::device(&client),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{MockGateway, with_config_home};

    #[test]
    fn dispatch_saves_config() {
        with_config_home(|_| {
            dispatch(Cli {
                command: Command::Config {
                    host: "192.0.2.9".to_string(),
                    password: "secret".to_string(),
                },
            })
            .unwrap();

            let saved = config::load().unwrap();
            assert_eq!(saved.host, "192.0.2.9");
            assert_eq!(saved.password, "secret");
        });
    }

    #[test]
    fn dispatch_status_uses_saved_gateway_host() {
        fn handler(line: &str) -> (&'static str, String) {
            assert!(line.starts_with("GET /cgi-bin/home.ha"));
            (
                "200 OK",
                "<table><tr><th>Broadband Status:</th><td>Connected</td></tr></table>".to_string(),
            )
        }

        let server = MockGateway::start(handler);
        with_config_home(|_| {
            config::save(server.host(), "secret").unwrap();

            dispatch(Cli {
                command: Command::Status,
            })
            .unwrap();

            assert!(
                server
                    .requests()
                    .iter()
                    .any(|request| request.starts_with("GET /cgi-bin/home.ha"))
            );
        });
    }

    #[test]
    fn dispatch_passthrough_show_logs_in_and_reads_page() {
        fn handler(line: &str) -> (&'static str, String) {
            if line.starts_with("GET /cgi-bin/ippass.ha") {
                ("200 OK", passthrough_page())
            } else {
                ("200 OK", "ok".to_string())
            }
        }

        let server = MockGateway::start(handler);
        with_config_home(|_| {
            config::save(server.host(), "secret").unwrap();

            dispatch(Cli {
                command: Command::Passthrough {
                    action: PassthroughAction::Show,
                },
            })
            .unwrap();

            let requests = server.requests();
            assert!(
                requests
                    .iter()
                    .any(|request| request.starts_with("POST /cgi-bin/login.ha"))
            );
            assert!(
                requests
                    .iter()
                    .any(|request| request.starts_with("GET /cgi-bin/ippass.ha"))
            );
        });
    }

    #[test]
    fn dispatch_passthrough_set_posts_selected_mode() {
        fn handler(line: &str) -> (&'static str, String) {
            if line.starts_with("GET /cgi-bin/ippass.ha") {
                ("200 OK", passthrough_page())
            } else {
                ("200 OK", "ok".to_string())
            }
        }

        let server = MockGateway::start(handler);
        with_config_home(|_| {
            config::save(server.host(), "secret").unwrap();

            dispatch(Cli {
                command: Command::Passthrough {
                    action: PassthroughAction::Set {
                        mode: "passthrough".to_string(),
                        passthrough_mode: Some("dhcps-fixed".to_string()),
                        mac: Some("AA:BB:CC:DD:EE:FF".to_string()),
                    },
                },
            })
            .unwrap();

            assert!(server.requests().iter().any(|request| {
                request.starts_with("POST /cgi-bin/ippass.ha")
                    && request.contains("allocmode=passthrough")
                    && request.contains("passmac=AA%3ABB%3ACC%3ADD%3AEE%3AFF")
            }));
        });
    }

    #[test]
    fn dispatch_restart_targets_post_expected_forms() {
        fn handler(line: &str) -> (&'static str, String) {
            if line.starts_with("GET /cgi-bin/ippass.ha") {
                (
                    "200 OK",
                    r#"<input name="nonce" value="login">"#.to_string(),
                )
            } else if line.starts_with("GET /cgi-bin/home.ha") {
                (
                    "200 OK",
                    r#"<form action="/cgi-bin/crestart.ha?1"><input name="nonce" value="broad"></form>"#
                        .to_string(),
                )
            } else if line.starts_with("GET /cgi-bin/restart.ha") {
                ("200 OK", r#"<input name="nonce" value="dev">"#.to_string())
            } else {
                ("200 OK", "posted".to_string())
            }
        }

        let server = MockGateway::start(handler);
        with_config_home(|_| {
            config::save(server.host(), "secret").unwrap();

            dispatch(Cli {
                command: Command::Restart {
                    target: RestartTarget::Broadband,
                },
            })
            .unwrap();
            dispatch(Cli {
                command: Command::Restart {
                    target: RestartTarget::Device,
                },
            })
            .unwrap();

            let requests = server.requests();
            assert!(
                requests
                    .iter()
                    .any(|request| request.starts_with("POST /cgi-bin/crestart.ha?1"))
            );
            assert!(
                requests
                    .iter()
                    .any(|request| request.starts_with("POST /cgi-bin/restart.ha"))
            );
        });
    }

    fn passthrough_page() -> String {
        r#"
            <input name="nonce" value="nonce">
            <select name="allocmode"><option value="normal" selected>Off</option></select>
            <select name="passmode"><option value="dhcps-fixed" selected>Fixed</option></select>
            <input name="passmac" value="AA:BB:CC:DD:EE:FF">
        "#
        .to_string()
    }
}
