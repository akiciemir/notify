<a id="readme-top"></a>

[![Contributors][contributors-shield]][contributors-url]
[![Forks][forks-shield]][forks-url]
[![Stargazers][stars-shield]][stars-url]
[![Issues][issues-shield]][issues-url]
[![License][license-shield]][license-url]

<br />
<div align="center">
  <a href="https://github.com/akiciemir/notify">
    <img src="assets/logo.svg" alt="Logo" width="80" height="80">
  </a>

  <h3 align="center">Notify</h3>

  <p align="center">
    A searchable notification center for Windows 11: your scripts and tools send notifications, Notify keeps, filters and shows them.
    <br />
    <a href="#usage"><strong>Explore the docs »</strong></a>
    <br />
    <br />
    <a href="https://github.com/akiciemir/notify/releases">Download</a>
    &middot;
    <a href="https://github.com/akiciemir/notify/issues/new?labels=bug">Report Bug</a>
    &middot;
    <a href="https://github.com/akiciemir/notify/issues/new?labels=enhancement">Request Feature</a>
    <br />
    English | <a href="README.tr.md">Türkçe</a>
  </p>
</div>

<details>
  <summary>Table of Contents</summary>
  <ol>
    <li><a href="#about-the-project">About The Project</a><ul><li><a href="#built-with">Built With</a></li></ul></li>
    <li><a href="#getting-started">Getting Started</a><ul><li><a href="#prerequisites">Prerequisites</a></li><li><a href="#installation">Installation</a></li></ul></li>
    <li><a href="#usage">Usage</a><ul><li><a href="#sending">Sending</a></li><li><a href="#the-pipe-protocol">The pipe protocol</a></li><li><a href="#configuration">Configuration</a></li><li><a href="#known-limits">Known limits</a></li></ul></li>
    <li><a href="#roadmap">Roadmap</a></li>
    <li><a href="#contributing">Contributing</a></li>
    <li><a href="#license">License</a></li>
    <li><a href="#contact">Contact</a></li>
    <li><a href="#acknowledgments">Acknowledgments</a></li>
  </ol>
</details>

<a id="about-the-project"></a>

## About The Project

Windows toasts disappear, and the ones from your own scripts mix with everything else. Notify is a separate channel for the notifications you care about:

- `notify send --title "Build failed"` from any script, or one JSON line over a named pipe from any program.
- Every notification is stored in a local SQLite history with full-text search, whether it popped up or not.
- Rules decide what pops up, what is only kept (`silent`) and what is dropped, and can pin an entry.
- Quiet hours (also across midnight), a manual quiet switch and "mute for 1 hour" in the tray. `urgent` still gets through if you want it to.
- Cards appear in a screen corner without taking focus, never over a full-screen game, video or presentation.
- `Win+Alt+N` opens the center: grouped by day, search, filters, pin, delete, mark read.
- Everything is in one `config.json` that reloads while Notify runs.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="built-with"></a>

### Built With

* [![Rust][Rust-badge]][Rust-url]
* [SQLite](https://sqlite.org) with FTS5, through [rusqlite](https://github.com/rusqlite/rusqlite)
* [egui / eframe](https://github.com/emilk/egui) for the center window
* [tray-icon](https://github.com/tauri-apps/tray-icon)

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="getting-started"></a>

## Getting Started

<a id="prerequisites"></a>

### Prerequisites

* Windows 11 x64

<a id="installation"></a>

### Installation

```powershell
irm https://raw.githubusercontent.com/akiciemir/notify/main/install.ps1 | iex
```

This puts `notify.exe` in `%LOCALAPPDATA%\notify`, starts it at sign-in and adds a Start menu entry. Add that folder to your `PATH` to call `notify` from any terminal.

To remove it:

```powershell
irm https://raw.githubusercontent.com/akiciemir/notify/main/uninstall.ps1 | iex
```

This keeps your history and config in `%USERPROFILE%\.config\aea\.notify\`. To delete them too, run `uninstall.ps1 -Purge` from a copy of this repository.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="usage"></a>

## Usage

| Command | What it does |
|---|---|
| `notify` | Starts Notify (tray icon). If it already runs, opens the center. |
| `notify send --title …` | Sends a notification; see below. |
| `notify open` | Opens the center (starts Notify first if needed). |
| `notify --quit` | Stops Notify. |
| `notify --version` | Prints the version. |

`Win+Alt+N` or a left click on the tray icon opens the center. The tray menu has Open, Quiet, Mute for 1 hour and Quit. A dot on the icon means unread notifications.

In the center, click an entry to show its full text (and mark it read); right-click it to pin, delete, open its link or mark it read/unread.

<a id="sending"></a>

### Sending

```text
notify send --title <text> [--body <text> | --body -] [--app <name>]
            [--priority low|normal|high|urgent] [--url <url or path>]
            [--icon <png or ico>] [--tag <tag>]...
```

`--body -` reads the body from standard input. Exit codes: `0` stored, `1` bad arguments, `2` Notify could not be reached or started, `3` Notify refused it (the message says why).

A PowerShell script:

```powershell
$ok = Test-Connection backup-nas -Count 1 -Quiet
if (-not $ok) { notify send --title "NAS is down" --app backup --priority high }
```

After a long command:

```powershell
cargo build --release; notify send --title "Build finished" --body "exit $LASTEXITCODE" --app cargo
```

Piping output into the body:

```powershell
git log -5 --oneline | notify send --title "Latest commits" --body - --app git
```

A local script that watches GitHub Actions for you:

```powershell
gh run watch; notify send --title "CI done" --url "https://github.com/OWNER/REPO/actions" --tag ci
```

Desklet widgets, Spaces or any other program can run `notify send` too, or write to the pipe directly.

<a id="the-pipe-protocol"></a>

### The pipe protocol

Pipe: `\\.\pipe\aea-notify-<your user SID>`. Only your user can connect; remote clients are refused. Write one JSON line, read one JSON line back:

```json
{"v":1,"op":"send","title":"Backup done","body":"42 GB","app":"backup","priority":"normal","tags":["nas"],"url":"https://example.com"}
```

```json
{"ok":true,"id":123}
```

Other operations: `{"v":1,"op":"open"}`, `{"v":1,"op":"quit"}`, `{"v":1,"op":"ping"}`. A failure answers `{"ok":false,"error":"…"}`. A notification dropped by a rule answers `{"ok":true}` with no `id`. Without `app`, the name of the program that connected is used. Lines are at most 64 KiB.

<a id="configuration"></a>

### Configuration

`%USERPROFILE%\.config\aea\.notify\config.json`. Every key is optional; Notify reloads the file when it changes. If the file is not valid JSON, the last good config stays and Notify tells you; a single bad rule or quiet range is skipped and the rest still work.

```json
{
  "hotkey": "win+alt+n",
  "popup": { "max_visible": 3, "timeout_ms": 6000, "corner": "bottom-right" },
  "quiet": {
    "allow_urgent": true,
    "schedule": [ { "days": ["mon","tue","wed","thu","fri"], "from": "23:00", "to": "08:00" } ]
  },
  "retention": { "days": 180, "max_entries": 50000 },
  "rules": [
    { "match": { "app": "ci", "title": "(?i)failed" }, "action": "popup", "pin": true },
    { "match": { "priority": "low" }, "action": "silent" }
  ],
  "theme": { "accent": "#7aa2f7" }
}
```

| Key | Default | Meaning |
|---|---|---|
| `hotkey` | `win+alt+n` | Opens the center. Modifiers `win`, `alt`, `ctrl`, `shift` plus one key `a`–`z`, `0`–`9` or `f1`–`f24`. If it cannot be registered, Notify says so and the tray still works. A change takes effect after a restart. |
| `popup.max_visible` | `3` | Cards on screen at once; the rest wait their turn. |
| `popup.timeout_ms` | `6000` | How long a card stays. The mouse over a card stops its timer. `urgent` cards stay until closed. |
| `popup.corner` | `bottom-right` | `bottom-right`, `bottom-left`, `top-right` or `top-left` of the primary screen, above the taskbar. |
| `quiet.allow_urgent` | `true` | `urgent` notifications still pop up during quiet time. |
| `quiet.schedule` | `[]` | Quiet ranges. `days`: `mon` … `sun`. `from`/`to`: `HH:MM`. `23:00`–`08:00` runs past midnight and belongs to the day it starts. Equal times mean the whole day. |
| `retention.days` | `180` | Entries older than this are deleted (pinned ones are kept). |
| `retention.max_entries` | `50000` | The oldest unpinned entries beyond this are deleted. |
| `rules` | `[]` | Checked in order; the first match decides. With no matching rule, `low` is `silent` and the rest `popup`. |
| `rules[].match.app` | – | App name, `*` and `?` wildcards, case-insensitive. |
| `rules[].match.title`, `.body` | – | Regular expressions (`(?i)` for case-insensitive). |
| `rules[].match.priority` | – | `low`, `normal`, `high` or `urgent`. |
| `rules[].match.source` | – | `cli` (`notify send`) or `pipe` (other programs). |
| `rules[].match.tag` | – | Matches when the notification has this tag. |
| `rules[].action` | – | `popup`, `silent` (only kept in the history) or `drop` (not kept at all). |
| `rules[].pin` | `false` | Pins the entry: it stays at the top and is never deleted by retention. |
| `theme.accent` | `#7aa2f7` | Accent color of cards and the center. |

Notify writes `notify.log` and `notify.db` in the same folder.

<a id="known-limits"></a>

### Known limits

- Notify does not read notifications from other Windows apps yet; that is planned for v0.2.
- It does not change Windows "Do not disturb"; there is no official API for that.
- A local path in `--url` is only shown in Explorer, never run.
- Titles are cut at 256 characters, bodies at 8 KiB and tags at 16; the entry is marked as cut.
- No sounds.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="roadmap"></a>

## Roadmap

- [x] Send from the command line and the pipe, history with search, rules, quiet hours, popups, center
- [ ] Read notifications from other Windows apps (v0.2)

See the [open issues](https://github.com/akiciemir/notify/issues) for a full list of proposed features (and known issues).

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="contributing"></a>

## Contributing

Contributions are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md).

1. Fork the Project
2. Create your Feature Branch (`git checkout -b feature/AmazingFeature`)
3. Commit your Changes (`git commit -m 'feat: add AmazingFeature'`)
4. Push to the Branch (`git push origin feature/AmazingFeature`)
5. Open a Pull Request

### Top contributors:

<a href="https://github.com/akiciemir/notify/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=akiciemir/notify" alt="contrib.rocks image" />
</a>

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="license"></a>

## License

Distributed under the GPL-3.0 License. See [`LICENSE.md`](LICENSE.md) for more information.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="contact"></a>

## Contact

Emir Akıcı - [akici.is-a.dev](https://akici.is-a.dev) - [@akiciemir](https://github.com/akiciemir)

Project Link: [https://github.com/akiciemir/notify](https://github.com/akiciemir/notify)

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="acknowledgments"></a>

## Acknowledgments

* [SQLite FTS5](https://sqlite.org/fts5.html)
* [egui](https://github.com/emilk/egui)
* [Best-README-Template](https://github.com/othneildrew/Best-README-Template)
* [Img Shields](https://shields.io)

<p align="right">(<a href="#readme-top">back to top</a>)</p>

[contributors-shield]: https://img.shields.io/github/contributors/akiciemir/notify.svg?style=for-the-badge
[contributors-url]: https://github.com/akiciemir/notify/graphs/contributors
[forks-shield]: https://img.shields.io/github/forks/akiciemir/notify.svg?style=for-the-badge
[forks-url]: https://github.com/akiciemir/notify/network/members
[stars-shield]: https://img.shields.io/github/stars/akiciemir/notify.svg?style=for-the-badge
[stars-url]: https://github.com/akiciemir/notify/stargazers
[issues-shield]: https://img.shields.io/github/issues/akiciemir/notify.svg?style=for-the-badge
[issues-url]: https://github.com/akiciemir/notify/issues
[license-shield]: https://img.shields.io/github/license/akiciemir/notify.svg?style=for-the-badge
[license-url]: https://github.com/akiciemir/notify/blob/main/LICENSE.md
[Rust-badge]: https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white
[Rust-url]: https://www.rust-lang.org/
