# Contributing

1. Fork the repository and create a branch from `main`.
2. Make the change. Keep it small and focused.
3. Run the checks before committing:

   ```powershell
   cargo fmt
   cargo clippy --all-targets -- -D warnings
   cargo test
   ```

4. Add a test for new behavior when it can be tested without a real desktop session.
5. Keep `README.md` (English) and `README.tr.md` (Turkish) in step.
6. Use [Conventional Commits](https://www.conventionalcommits.org/) for commit messages, for example `fix: handle an empty config file`.
7. Open a pull request that says what changed and why.

## Manual test

Tests cover rules, quiet hours, limits, the database and the pipe. These need a real desktop; check them before a release:

- [ ] `notify.exe` starts and shows the tray icon. A second `notify.exe` opens the center and exits.
- [ ] `notify send --title test` exits with 0 and the entry is in the center. The tray icon gets a dot.
- [ ] `notify --quit` ends the daemon. With the daemon stopped, `notify send --title x` starts it and exits with 0.
- [ ] A 200 KiB body (`Get-Content big.log -Raw | notify send --title big --body -`) exits with 0 and the entry is marked as cut. `notify send --title "   "` exits with 1.
- [ ] With the daemon stopped, a send whose output is captured returns at once (`python -c "import subprocess; subprocess.run(['notify','send','--title','x'], capture_output=True)"`).
- [ ] Clicking a card without a link opens the center with that entry open.
- [ ] Two `notify send` started at the same moment with the daemon stopped: one daemon runs, both entries are stored.
- [ ] Five quick sends: three cards show, the rest follow as cards close.
- [ ] Typing in Notepad while a card appears: the caret stays in Notepad.
- [ ] `--priority urgent` stays until closed. The mouse over a card stops its timer.
- [ ] `--url https://…` opens the browser. A local file path is shown selected in Explorer and is not run.
- [ ] A full-screen video: no card appears, the entry is still stored.
- [ ] 150 % display scaling: cards and text are sharp and the right size. Two monitors: cards stay on the primary one.
- [ ] `Win+Alt+N` opens the center; pressing it again brings it to the front.
- [ ] Search finds `c++` and `fail`. Filters combine. Pinning moves an entry to the top.
- [ ] With the center open, a new send shows up within a second. Closing the center ends `notify.exe center`; the daemon keeps running.
- [ ] Scrolling stays smooth with 50 000 entries.
- [ ] Restart Explorer: the tray icon comes back.
- [ ] `install.ps1` and `uninstall.ps1` (with and without `-Purge`).
- [ ] The daemon uses under 40 MB of memory in Task Manager.

By contributing, you agree that your contribution is licensed under GPL-3.0.
