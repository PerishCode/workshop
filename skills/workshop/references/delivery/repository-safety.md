# Repository safety

Protected baseline checkouts live under managed repository roots (`~/Projects/<domain>/<repo>`) and apply independently of external issue tracking.

- Treat primary baselines as read-only inspection roots.
- Resolve the remote default branch from `origin/HEAD` (check the remote when missing or stale) rather than assuming `main`.
- Fast-forward a baseline only after verifying it is on the remote default branch, clean, free of local-only commits, and undiverged, and only when updating serves the task.
- Leave dirty, off-branch, ahead, or diverged baselines intact. Continue read-only investigation with qualified conclusions, or open an isolated worktree from a verified base (local-ahead base when descendant of `origin/<base>`, or freshly fetched `origin/<base>`).
- Keep repository `AGENTS.md` technical checks and tighter safety rules subordinate to baseline protection.

## Hard redlines

- Never edit or generate files, install dependencies, build, test, format, commit, switch branches, stash, rebase, reset, clean, or force-merge inside a protected baseline checkout.
- Never auto-repair an abnormal primary checkout.

## macOS TCC responsibility and honeypot boundaries

All agent subprocesses spawned through `workshopd -> --runtime-host` inherit `responsible_pid = workshopd` under macOS Transparency, Consent, and Control (TCC). Any read or directory listing against a TCC-protected path triggers a macOS permission dialog attributed to `workshopd` or fails in headless sessions.

- Never run unconstrained `find ~`, recursive scans of `$HOME` top-level, or glob walks rooted at `~`.
- Never touch TCC-protected honeypot paths: `~/Desktop`, `~/Documents`, `~/Downloads`, `~/Movies`, `~/Music`, `~/Pictures`, or `/Volumes`.
- Scope every search and file discovery explicitly to known working roots (`~/Projects`, `~/.local/state/workshop`, `~/.config`).
