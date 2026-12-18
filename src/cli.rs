//! Command line: `notify`, `notify --daemon`, `notify center`, `notify open`,
//! `notify --quit`, `notify --version`, `notify send --title ...`.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// `background` is true when autostart or `send` started the daemon.
    Daemon {
        background: bool,
    },
    /// `id`: open on this notification.
    Center {
        id: Option<i64>,
    },
    Open,
    Quit,
    Send(SendArgs),
    Version,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SendArgs {
    pub title: String,
    pub body: Option<BodySource>,
    pub app: Option<String>,
    pub priority: Option<String>,
    pub url: Option<String>,
    pub icon: Option<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BodySource {
    Text(String),
    Stdin,
}

pub const USAGE: &str = "usage: notify [--daemon | --quit | --version | center [--id <n>] | open | send --title <text> [--body <text>|-] [--app <name>] [--priority low|normal|high|urgent] [--url <url|path>] [--icon <png|ico>] [--tag <tag>]...]";

pub fn parse(args: &[String]) -> Result<Command, String> {
    let Some((first, rest)) = args.split_first() else {
        return Ok(Command::Daemon { background: false });
    };
    let single = match first.as_str() {
        "--daemon" => Some(Command::Daemon { background: true }),
        "--quit" => Some(Command::Quit),
        "--version" => Some(Command::Version),
        "center" => return parse_center(rest),
        "open" => Some(Command::Open),
        "send" => None,
        other => return Err(format!("unknown command: {other}")),
    };
    if let Some(cmd) = single {
        return match rest.first() {
            Some(extra) => Err(format!("unexpected argument: {extra}")),
            None => Ok(cmd),
        };
    }
    let mut s = SendArgs::default();
    let mut title = None;
    let mut it = rest.iter();
    while let Some(flag) = it.next() {
        let v = it
            .next()
            .ok_or_else(|| format!("{flag} needs a value"))?
            .clone();
        match flag.as_str() {
            "--title" => title = Some(v),
            "--body" if v == "-" => s.body = Some(BodySource::Stdin),
            "--body" => s.body = Some(BodySource::Text(v)),
            "--app" => s.app = Some(v),
            "--priority" => s.priority = Some(v),
            "--url" => s.url = Some(v),
            "--icon" => s.icon = Some(v),
            "--tag" => s.tags.push(v),
            _ => return Err(format!("unknown option: {flag}")),
        }
    }
    s.title = title.ok_or("send needs --title")?;
    if s.title.trim().is_empty() {
        return Err("--title must not be blank".into());
    }
    if let Some(p) = &s.priority
        && crate::model::Priority::parse(p).is_none()
    {
        return Err(format!("unknown priority: {p} (low, normal, high, urgent)"));
    }
    Ok(Command::Send(s))
}

fn parse_center(rest: &[String]) -> Result<Command, String> {
    match rest {
        [] => Ok(Command::Center { id: None }),
        [flag, n] if flag == "--id" => n
            .parse()
            .map(|id| Command::Center { id: Some(id) })
            .map_err(|_| format!("--id needs a number: {n}")),
        [extra, ..] => Err(format!("unexpected argument: {extra}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn no_args_is_daemon() {
        assert_eq!(parse(&[]), Ok(Command::Daemon { background: false }));
        assert_eq!(
            parse(&args(&["--daemon"])),
            Ok(Command::Daemon { background: true })
        );
    }

    #[test]
    fn send_full() {
        let got = parse(&args(&[
            "send",
            "--title",
            "T",
            "--body",
            "B",
            "--app",
            "ci",
            "--priority",
            "high",
            "--url",
            "https://x",
            "--icon",
            "C:\\i.png",
            "--tag",
            "a",
            "--tag",
            "b",
        ]));
        assert_eq!(
            got,
            Ok(Command::Send(SendArgs {
                title: "T".into(),
                body: Some(BodySource::Text("B".into())),
                app: Some("ci".into()),
                priority: Some("high".into()),
                url: Some("https://x".into()),
                icon: Some("C:\\i.png".into()),
                tags: vec!["a".into(), "b".into()],
            }))
        );
    }

    #[test]
    fn send_body_stdin() {
        let Ok(Command::Send(s)) = parse(&args(&["send", "--title", "T", "--body", "-"])) else {
            panic!("expected send");
        };
        assert_eq!(s.body, Some(BodySource::Stdin));
    }

    #[test]
    fn send_requires_title() {
        assert!(parse(&args(&["send", "--body", "B"])).is_err());
    }

    #[test]
    fn unknown_flag_errors() {
        assert!(parse(&args(&["send", "--title", "T", "--x"])).is_err());
    }

    #[test]
    fn other_commands() {
        assert_eq!(parse(&args(&["center"])), Ok(Command::Center { id: None }));
        assert_eq!(
            parse(&args(&["center", "--id", "42"])),
            Ok(Command::Center { id: Some(42) })
        );
        assert!(parse(&args(&["center", "--id", "x"])).is_err());
        assert!(parse(&args(&["center", "--id"])).is_err());
        assert_eq!(parse(&args(&["open"])), Ok(Command::Open));
        assert_eq!(parse(&args(&["--quit"])), Ok(Command::Quit));
        assert_eq!(parse(&args(&["--version"])), Ok(Command::Version));
        assert!(parse(&args(&["center", "extra"])).is_err());
        assert!(parse(&args(&["send", "--title"])).is_err());
    }

    #[test]
    fn blank_title_and_bad_priority_are_argument_errors() {
        assert!(parse(&args(&["send", "--title", "   "])).is_err());
        assert!(parse(&args(&["send", "--title", "T", "--priority", "loud"])).is_err());
        assert!(parse(&args(&["send", "--title", "T", "--priority", "Urgent"])).is_ok());
    }
}
