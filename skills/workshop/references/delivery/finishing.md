# Finish with evidence and retire execution directories

Complete delivery once acceptance conditions hold, required work is done, and validation results, delivery links, and remaining risks are recorded. If delivering a scoped slice, reduce scope explicitly and track the remainder before closing. On pause, failure, or cancellation, record the reason, recoverable artifacts, and next action.

## Default: checkpoint, hand off, remove

Retire the owned worktree at delivery, phase handoff, review wait, or pause:

1. Inspect ownership, current HEAD, tracked/untracked changes, ignored files, shared links, and active processes.
2. Make source recoverable outside the directory: record the exact commit SHA and a surviving named local branch, recovery ref, or published review branch.
3. Preserve uncommitted source via a scoped commit or verified private patch/archive, and keep only local evidence with a continuing use per [local material](../local/artifacts.md).
4. Record repository, SHA/ref, branch, push/merge state, retained material, validation, and next action in the delivery record so recovery never depends on the worktree path.
5. Leave the directory and run `finish` from outside it.

## Retire the owned checkout

Use the root, item, and local session UUID from [open](worktrees.md):

```sh
workshop workspace push [--repo-root "$repo"] [--branch "$branch"] [--remote origin] [--timeout 15]
workshop workspace finish --worktree-root "$root" --item "$item" --session-id "$session" [--push]
workshop item integrate --item "$item" --target-branch main --merge-sha "$sha" [--push]
```

- `workspace push` runs a non-interactive fast-forward-only `git push` (default 15s timeout, no retries, no auto-rebase, no `--force`) and fails fast on detached HEAD or non-fast-forward rejection.
- Default `finish` execution removes a verified, idle linked checkout via native Git without committing, pushing, merging, deleting branches, or force-pruning. Add `--push` to quick-fail push the current/target branch cleanly before worktree removal, or `--dry-run` to inspect readiness (`Ready` still requires execution).
- For a detached HEAD at an unreferenced commit, preserve it on a named local branch first; verify the recovery ref returned by `finish` alongside the original topic branch.
- Resolve in-scope disposable outputs or blocking shared links (without following link targets) and retry when `Retained` blocks on local material or active checks.
- Confirm `Removed` (path, registration, and dedicated gitdir absent; checkpoint survives). For `Retained`, `Partial`, or `Unverified`, inspect the cause and resolve only understood permission blockers on that exact path without force-pruning or destroying unverified state.
- Resume later by opening a fresh worktree from the recorded checkpoint and verifying the base. Verify squash merges via PR/commit evidence rather than ancestor checks alone.

## Exception: retain a directory

Retain a worktree only for a concrete continuing writer, a running runtime dependency on that path, or an unresolved preservation blocker. Record owner, blocker/purpose, next action, and exit condition, and re-evaluate at the next handoff. Account for every worktree created or reused (including auxiliary ones) at completion.

For selective artifact cleanup inside an active worktree, use [local cleanup](cleanup.md).

## Hard redlines

- Never remove another writer's worktree, stop its processes, bypass a live lock, or manufacture tickets for historical checkouts.
- Never discard uncommitted source or historical material without explicit authorization.
- Keep credentials and private data out of issue trackers, handoff records, and public materials.
