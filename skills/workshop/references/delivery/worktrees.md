# Execute mutations in owned worktrees

Use `workshop workspace` and native Git for each managed delivery, including auxiliary checkouts.

## Enter a writing session

Establish delivery ownership for the target repository first, then pick the verified primary repository path, item key, and target name:

```sh
workshop workspace doctor --repo-root "$repo"
workshop workspace open --repo-root "$repo" --item "$item" --target "$target" --branch "$topic"
```

- `doctor` inspects primary branch, dirtiness, tracking state, and staleness read-only. Check file counts and linked registrations separately.
- `open` verifies the remote default branch, respects local-ahead `<base>` (or fetches `origin/<base>` when origin is ahead/absent locally), and creates `~/Projects/.worktrees/<item>/<target>`.
- Keep `checkout.ticket.root` and `checkout.ticket.session_id` locally for the writer and out of shared issue trackers and public records.
- For Rust repositories (`Cargo.toml` present), `workshopd` shares `CARGO_TARGET_DIR=<state_dir>/cache/cargo/<12-char-repo-hash>` across worktrees unless `CARGO_TARGET_DIR` is already set or `WORKSHOP_SHARED_CARGO_TARGET=0` is opted out.
- Reuse an active checkout by repeating `open` with `--session-id "$session" --resume "$checkpoint"` matching current HEAD. For a handoff of a retained checkout, confirm the prior writer stopped and match the recorded item, repository, branch, and checkpoint first.
- Recreate a retired checkout with `open ... --resume <full-checkpoint-SHA>` and omit the retired session ID; verify `checkout.head_sha` and `checkout.ticket.base` before continuing.

## Verify the working directory before mutations

```sh
cd "$root" && workshop workspace check --worktree-root "$root"
```

Run `check` before each batch of edits, builds, tests, or commits, and use the verified absolute root for every tool call and patch path. Compare `checkout.ticket` against the expected root, common repository, origin identity, item, session ID, and topic. Resolve any nonzero exit or reported mismatch before writing.

## Record the checkout

- Name `--item` with the human-readable issue or task key (for example `iter` or `DEV-1`), matching the owning tracker key when externally tracked.
- Default `--target` to the repository name; add a short suffix only when two writers need parallel directories.
- Reuse the item's worktree across active phases, fixes, or retries; assign one writing session per worktree and separate directories/branches per concurrent writer.
- Record repository identity, absolute path, branch, base SHA, and fetch timestamp (or `worktree: N/A` with reason for non-Git/runtime work) in the delivery record.

## Bound the directory lifetime

- Tie each worktree to the current writing session and its deliverable; retire it at delivery, review handoff, or pause via [finishing](finishing.md) even when the parent item stays open.
- Open a second directory only for a concurrent writer, an incompatible base, or an isolated experiment, and retire it as soon as that need ends.
- Use Git object reads and diffs for read-only comparisons; retain a directory only with an active use, owner, and exit condition.
- Use [cleanup](cleanup.md) for selective artifact recovery inside an active worktree.

## Depend on an unmerged candidate

When a task depends on an unmerged upstream branch on `origin`, add `--candidate <branch> --pin <full-SHA>` to `open`:

- Verify both default and candidate refs, check upstream scope/status, and record both SHAs, repository/ref, fetch timestamp, upstream item/PR, and dependency reason.
- Keep patches separately reviewable against the pinned candidate; record default-branch integration base and conflict ownership separately and keep dependencies open until satisfied.

## Hard redlines

- Keep primary checkouts read-only; resolve `open`/`check` failures instead of falling back to primary or an arbitrary existing directory.
- Leave active writers' sessions and unowned directories untouched; never take a session ID from an active writer or reset a mismatched tip to force a match.
- Never merge an upstream Draft or duplicate its commits into a default-branch PR merely to obtain components.
