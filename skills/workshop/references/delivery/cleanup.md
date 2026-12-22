# Reclaim local worktree artifacts

Use for selective artifact recovery inside an active worktree or for explicitly scoped local maintenance. For whole-worktree retirement at delivery, handoff, or pause, follow [finishing](finishing.md).

## Route and select

- Inspect only the current owned worktree (or the exact root requested for broader maintenance). For an explicitly requested whole-worktree inventory, establish physical root, exclusions, `.git`/`commondir` registration relationships, and coverage limits before any selection or deletion.
- Separate read-only inventory from deletion authorization: within an authorized cleanup request, reclaim verified rebuildable directories without repeated confirmation; pause only the affected selection if uncertainty appears.
- Prefer the repository's documented cleanup command when its exact scope is verified; otherwise select exact directories with `workshop workspace`.
- Verify rebuildability from build config/commands, check running builds/watchers and shared output consumers, and select only verified disposable children inside mixed parents (for example `cache`/`out` without `screenshots`/`runtime`).

## Scan and plan

```sh
workshop workspace scan --root "$root" --limit 20
workshop workspace plan --root "$root" \
  --target .artifacts/tools-pack/cache --target .artifacts/tools-pack/out \
  --reason '<rebuild command and why outputs are no longer needed>' \
  --retained .artifacts/tools-pack/screenshots --retained .artifacts/tools-pack/runtime
```

- `scan` inventories common ignored directories up to two levels deep (limits: 1,000 visits, 60s, 1-100 matches). Account for truncated paths separately.
- `plan` stores a private plan under `~/.local/state/workshop/cleanup` (override with `WORKSHOP_CLEANUP_STATE`; up to 50 targets and 50 retained paths) after checking canonical paths, Git status, nested repos, symlinks, hard links, fingerprints, and visible processes.
- Pass `--retained` for important ignored evidence so the tool fingerprints it separately. Track [local material](../local/artifacts.md) for any investigation files.

## Execute, verify, and retire

1. Inspect `plan.id`, selected paths, reasons, and blockers to confirm everything sits inside authorized scope.
2. Run `workshop workspace apply --plan-id "$plan"`. `apply` re-verifies identity, HEAD, status, retained evidence, fingerprints, and processes, stages each target to `.cleanup-<plan-id>-<index>`, rechecks its fingerprint, and removes that staged directory.
3. Verify every row shows `Deleted`, `complete` is true, and `preserved` is true before reporting success. Report estimated allocated bytes separately from filesystem available-space delta.
4. Run `workshop workspace retire --plan-id "$plan"` only after full success and retirement of the owning worktree; keep partial reports, locks, and recovery paths intact for inspection.

## Whole-worktree removal

Classify each checkout by execution state and checkpoint via [workspace finish](finishing.md), keeping integration evidence distinct from source recoverability.

## Hard redlines

- Never run `git clean -fdx`, recursively delete mixed parents (`.tmp`, `.artifacts`), or execute cleanup on a primary checkout.
- Never run an unknown `clean` script to discover what it deletes, bypass blockers, edit plan JSON, or delete active locks, shared caches, or another task's outputs.
- Never rebuild artifacts or install dependencies merely to validate cleanup.
