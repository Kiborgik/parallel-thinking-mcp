use std::fmt::Display;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use clap::{Args, Parser, Subcommand};

use crate::archive::{self, Archive, HistoryArgs};
use crate::http;
use crate::input::View;
use crate::model::wire;
use crate::rules;
use crate::service::{Limits, Service};

#[derive(Parser)]
#[command(name = rules::SERVER_NAME, version, about = rules::CLI_ABOUT)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Serve(ServeArgs),
    Ls {
        #[arg(long, help = rules::OPEN_ONLY_HELP)]
        open_only: bool,
        #[arg(long, default_value_t = 0, help = rules::OFFSET_HELP)]
        offset: usize,
        #[arg(long, default_value_t = rules::PAGE_DEFAULT, help = rules::LIMIT_HELP)]
        limit: usize,
        #[command(flatten)]
        target: Target,
    },
    History(HistoryArgs),
    Show {
        id: String,
        #[arg(long, value_enum, default_value_t = View::Full)]
        view: View,
        #[arg(long)]
        branch: Option<String>,
        #[command(flatten)]
        target: Target,
    },
    Export {
        id: String,
        #[command(flatten)]
        target: Target,
    },
    Stats(Target),
}

#[derive(Args)]
struct Target {
    #[arg(long, default_value = rules::DEFAULT_ADDR)]
    addr: String,
}

#[derive(Args)]
struct ServeArgs {
    #[command(flatten)]
    target: Target,
    #[arg(long, default_value_t = rules::ACTIVE_TTL_SECS)]
    active_ttl: u64,
    #[arg(long, default_value_t = rules::CONCLUDED_TTL_SECS)]
    concluded_ttl: u64,
    #[arg(long, default_value_t = rules::SWEEP_SECS)]
    sweep: u64,
    #[arg(long, default_value_t = rules::MAX_SESSIONS)]
    max_sessions: usize,
    #[arg(long, default_value_t = rules::MAX_NODES)]
    max_nodes: usize,
    #[arg(long, default_value_t = 0, value_parser = history_days, help = rules::HISTORY_DAYS_HELP)]
    history_days: u32,
}

fn history_days(days: &str) -> Result<u32, &'static str> {
    match days.parse() {
        Ok(value @ (0 | rules::HISTORY_DAYS)) => Ok(value),
        _ => Err(rules::BAD_HISTORY_DAYS),
    }
}

pub fn run() -> ExitCode {
    match Cli::parse().command {
        Command::Serve(args) => serve(args),
        Command::Ls {
            open_only,
            offset,
            limit,
            target,
        } => get(
            &target.addr,
            rules::SESSIONS_PATH,
            &[
                ("open_only", open_only.to_string()),
                ("offset", offset.to_string()),
                ("limit", limit.to_string()),
            ],
        ),
        Command::History(args) => match archive::run(args) {
            Ok(text) => {
                println!("{text}");
                ExitCode::SUCCESS
            }
            Err(error) => fail(&error),
        },
        Command::Show {
            id,
            view,
            branch,
            target,
        } => fetch(&target.addr, &id, view, branch.as_deref()),
        Command::Export { id, target } => fetch(&target.addr, &id, View::Markdown, None),
        Command::Stats(target) => get(&target.addr, rules::STATS_PATH, &[]),
    }
}

fn fail(error: &dyn Display) -> ExitCode {
    eprintln!("{error}");
    ExitCode::FAILURE
}

fn serve(args: ServeArgs) -> ExitCode {
    let addr = args.target.addr;
    let positive = [args.active_ttl, args.concluded_ttl, args.sweep]
        .iter()
        .all(|value| *value > 0)
        && args.max_sessions > 0
        && args.max_nodes > 0;
    if !http::is_loopback_authority(&addr) || !positive {
        return fail(&rules::BAD_SERVE_ARGS);
    }
    let limits = Limits {
        max_sessions: args.max_sessions,
        max_nodes: args.max_nodes,
        active_ttl: Duration::from_secs(args.active_ttl),
        concluded_ttl: Duration::from_secs(args.concluded_ttl),
        history_days: args.history_days,
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => return fail(&error),
    };
    match runtime.block_on(listen(addr, limits, Duration::from_secs(args.sweep))) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(&error),
    }
}

async fn listen(addr: String, limits: Limits, sweep: Duration) -> std::io::Result<()> {
    let service = Arc::new(match Archive::local() {
        Ok(archive) => Service::with_archive(limits, archive),
        Err(error) => {
            if limits.history_days > 0 {
                eprintln!("{error}");
            }
            Service::new(limits)
        }
    });
    let sweeper = Arc::clone(&service);
    let sweep = if limits.history_days > 0 {
        sweep.min(limits.concluded_ttl / 2)
    } else {
        sweep
    };
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(sweep);
        ticker.reset();
        loop {
            ticker.tick().await;
            sweeper.sweep(Instant::now());
        }
    });
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    println!(
        "{}",
        rules::fill(
            rules::LISTENING,
            &[rules::SERVER_NAME, &addr, rules::MCP_PATH]
        )
    );
    axum::serve(listener, http::router(service))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
}

fn fetch(addr: &str, id: &str, view: View, branch: Option<&str>) -> ExitCode {
    if !rules::is_session_id(id) {
        return fail(&rules::BAD_SESSION_ID);
    }
    let path = format!("{}/{id}", rules::SESSIONS_PATH);
    let mut query = vec![("view", wire(&view))];
    query.extend(branch.map(|branch| ("branch", branch.to_string())));
    get(addr, &path, &query)
}

fn get(addr: &str, path: &str, query: &[(&str, String)]) -> ExitCode {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .proxy(None)
        .build()
        .into();
    let request = query.iter().fold(
        agent.get(format!("http://{addr}{path}")),
        |request, (key, value)| request.query(key, value),
    );
    match request.call() {
        Ok(mut response) => {
            let ok = response.status().is_success();
            match response.body_mut().read_to_string() {
                Ok(body) => {
                    println!("{}", body.trim_end());
                    if ok {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::FAILURE
                    }
                }
                Err(error) => fail(&error),
            }
        }
        Err(error) => fail(&error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_commands_accept_live_pages_and_local_history() {
        let id = "h0123456789abcdef0123456789abcdef";
        for (args, expected) in [
            (vec!["serve"], 0),
            (vec!["serve", "--history-days", "0"], 0),
            (vec!["serve", "--history-days", "7"], rules::HISTORY_DAYS),
        ] {
            let cli = Cli::try_parse_from(std::iter::once(rules::SERVER_NAME).chain(args)).unwrap();
            assert!(matches!(cli.command, Command::Serve(args) if args.history_days == expected));
        }
        for args in [
            vec!["ls", "--open-only", "--offset", "50", "--limit", "15"],
            vec!["history", "list", "--limit", "10", "--search", "é"],
            vec!["history", "show", id],
            vec!["history", "export", id],
            vec!["history", "delete", id],
            vec![
                "history",
                "stats",
                "--project",
                "p",
                "--milestone",
                "m",
                "--client",
                "c",
                "--kind",
                "verify",
                "--outcome",
                "resolved",
                "--since",
                "500",
                "--before",
                "600",
            ],
        ] {
            Cli::try_parse_from(std::iter::once(rules::SERVER_NAME).chain(args)).unwrap();
        }
        for days in ["-1", "1", "8"] {
            assert!(
                Cli::try_parse_from([rules::SERVER_NAME, "serve", "--history-days", days]).is_err()
            );
        }
    }
}
