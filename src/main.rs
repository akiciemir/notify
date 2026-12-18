use std::process::ExitCode;

use notify::cli::{self, BodySource, Command};
use notify::ipc::client::{self, ClientError};
use notify::ipc::proto::{Request, Response, VERSION};
use notify::model::{MAX_BODY_BYTES, MAX_TITLE_CHARS};
use notify::win::sid::pipe_name;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = match cli::parse(&args) {
        Ok(cmd) => cmd,
        Err(e) => {
            eprintln!("notify: {e}\n{}", cli::USAGE);
            return ExitCode::from(1);
        }
    };
    match cmd {
        Command::Version => {
            println!("notify {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Command::Send(args) => send(args),
        Command::Open => finish(client::send_with_autostart(&Request::Open { v: VERSION })),
        Command::Quit => match client::request(&pipe_name(), &Request::Quit { v: VERSION }, 2000) {
            // Nothing running is the state `--quit` asks for.
            Err(ClientError::Unreachable) => ExitCode::SUCCESS,
            other => finish(other),
        },
        Command::Daemon { background } => {
            notify::app::run(background);
            ExitCode::SUCCESS
        }
        Command::Center { id } => match notify::center::run(id) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                notify::log::line(&format!("center: {e}"));
                ExitCode::from(1)
            }
        },
    }
}

fn send(args: cli::SendArgs) -> ExitCode {
    let body = match args.body {
        Some(BodySource::Stdin) => Some(client::read_body(&mut std::io::stdin().lock())),
        Some(BodySource::Text(t)) => Some(t),
        None => None,
    };
    // A bit over the daemon's limits, so the request stays small and the daemon still
    // sees the excess and marks the entry as cut.
    let body = body.map(|b| client::clip(b, MAX_BODY_BYTES + 4));
    let title: String = args.title.chars().take(MAX_TITLE_CHARS + 1).collect();
    let req = Request::Send {
        v: VERSION,
        source: Some("cli".into()),
        app: args.app,
        title,
        body,
        priority: args.priority,
        tags: args.tags,
        url: args.url,
        icon: args.icon,
    };
    finish(client::send_with_autostart(&req))
}

/// Exit codes: 0 done, 2 daemon unreachable, 3 daemon refused.
fn finish(result: Result<Response, ClientError>) -> ExitCode {
    match result {
        Ok(r) if r.ok => ExitCode::SUCCESS,
        Ok(r) => {
            eprintln!("notify: {}", r.error.unwrap_or_else(|| "refused".into()));
            ExitCode::from(3)
        }
        Err(ClientError::Unreachable) => {
            eprintln!("notify: the Notify daemon is not running and could not be started");
            ExitCode::from(2)
        }
        Err(ClientError::Io(e)) => {
            eprintln!("notify: {e}");
            ExitCode::from(2)
        }
    }
}
