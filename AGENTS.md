# workshop

## Principles

- This repo is the single home of the user's working rhythms, shared by Codex and Antigravity CLI (`agy`). The global `~/.codex/AGENTS.md` stays empty. Published skills live under `skills/`: `workshop` is the core Workshop platform skill. Optional organization-specific overlay skills (`skills/<overlay>/`) and their bound tools coexist locally and are excluded by `workshop publish`.
- `SKILL.md` routes to workflows under `references/` as needed. Add and split guides as the work evolves. When a business system takes over, remove duplicate instructions and keep the link only while the handoff still needs it.
- Follow [local material](skills/workshop/references/local/artifacts.md) for process output, reusable tools and accepted results. Native state stores have actual readers and lifecycles outside task scratch work.
- Conventions are enforced by code, not by prose, and code carries no comments. `guard.json` is the source of truth for the allowed file layout and every limit and pattern; its schema is version 3, and the guard rejects anything outside it. When a rule changes, change `guard.json`, the guard, and its tests in the same commit.
- Agents read an installed snapshot, never the working tree, so half-finished edits never reach a running agent.
- The `workshop` skill uses the native `workshop` CLI for delivery. A skill's bundled Node code is developed as a tool bound to it (`"skill"` in the tool's `package.json`), with no runtime dependencies; install merges the tool's `bin/`, `dist/`, and `resources/` into the skill's `scripts/<tool>/` and renders `{{script:<tool>}}` in its markdown — a skill-root path inside code, a file-relative path in links. Skill directories in the repo hold markdown only.
- Team skill pools are source material, never kept on disk: to absorb from one, clone it into a temporary directory, carry over only what is needed, and delete the clone.
- Rules migrate here verbatim in meaning; do not invent new rules while moving them.
- The repo is outside the Plane-managed roots: edit it directly on the assigned branch.
- When a workflow feels off in use, follow the upstream repository feedback guide and leave the fix to a separate task.

## Top-down architecture

- `apps/api` builds the Rust daemon `workshopd`. `apps/cli` builds the Rust command `workshop`. `apps/lathe` builds the standalone Rust agent runner `lathe`. `apps/api` and `apps/cli` use libraries under `crates/` and stay independent of each other; `apps/lathe` has no workspace crate dependencies.
- `crates/core` owns domain types. Each of `crates/runtime`, `crates/workspace`, `crates/tls`, `crates/store` and `crates/channel` can use only core among local crates.
- `apps/web` uses only `packages/components`, `packages/client` and `packages/chart` for workspace dependencies. Compose Svelte 5 views and domain components without raw HTML or styles.
- `packages/components/src/ui` owns markup and styles and composes the internal token, bone and sign layers. `packages/chart/src` owns ECharts wrappers, token theme bridge and 12-column panel grid markup/styles. Bone stays independent of CSS custom properties. Client, components and chart remain independent of each other and the app.
- Use single words for identifiers and module names. Capitalize component names. Keep code comment-free, formatted by `rustfmt` and Biome, and within 500 lines, 4 indentation levels, 10 children per directory and four levels below source and test roots.

## Layout

```
skills/<name>/SKILL.md              entry: frontmatter name + description, then routing (workshop and optional overlays)
skills/<name>/references/**        guides nested by topic, reachable by links from SKILL.md
<snapshot>/<skill>/scripts/<tool>/ merged at install from a tool bound to that skill
apps/{api,cli,lathe,web}/          daemon, command, standalone runner and Workbench
embeds/chrome/                     Manifest V3 Chrome extension bridge
crates/{core,runtime,workspace,tls,store,channel}/  domain and native services
packages/{components,client,chart,interact,metatool,template}/  workspace libraries
tools/{guard,install,uninstall}/       repository tools
packages/<pkg>/                    libraries other packages depend on through workspace:*
{tools,packages}/<pkg>/src/        TypeScript sources and library components
{tools,packages}/<pkg>/tests/      <word>.test.ts only, importing sources via "@/…"
{tools,packages}/<pkg>/resources/  static json / txt data, loaded through packages/metatool
```

The root `package.json` keeps only the `guard` and `format` scripts; each package declares its own dependencies and scripts.

## Key files

| File | Role |
|-|-|
| [skills/workshop/SKILL.md](skills/workshop/SKILL.md) | Generic Workshop platform skill: workbench, worktrees, local material and maintenance |
| [guard.json](guard.json) | Allowed and required files, limits, naming and dependency patterns |
| [tools/guard/src/index.ts](tools/guard/src/index.ts) | Guard entry; each rule lives beside it |
| [tools/install/src/index.ts](tools/install/src/index.ts) | Build release binaries in Cargo, the web bundle and Chrome extension with pnpm, install them in `~/.local/bin`, `~/.local/state/workshop/web` and `~/.local/state/workshop/embeds/chrome`, snapshot every skill under `skills/` into `~/.local/state/workshop/skills` with bound tools merged and placeholders rendered, and link each into `~/.codex/skills` and `~/.gemini/antigravity-cli/skills` |
| [tools/uninstall/src/index.ts](tools/uninstall/src/index.ts) | Remove agent links, snapshot, binaries and web bundle |
| [packages/metatool/src/index.ts](packages/metatool/src/index.ts) | Shared test helpers and resource loading for every package |
| [packages/template/src/index.ts](packages/template/src/index.ts) | Skill script templates and shared agent installation paths |
| [.githooks/pre-commit](.githooks/pre-commit) | Runs the guard before every commit |

## Daily workflow

Prerequisites include Rust with edition 2024 support, Node.js 24+ and pnpm 11+ (no `engines` field; this line is the source of truth). After cloning, run `pnpm install` once. The tools compile in `postinstall` and the guard package enables the pre-commit hook.

1. Edit the relevant layers. For Rust changes run `cargo check --workspace` and `cargo test --workspace`.
2. For TypeScript and Svelte changes, run `pnpm -r test` and `pnpm -r typecheck`; rebuild compiled packages with `tsc -p tsconfig.json` (pnpm skips `postinstall` when the lockfile is unchanged).
3. Run `pnpm format` and `pnpm guard`, then commit; the pre-commit hook runs `pnpm guard` again.
4. Push, then run `pnpm -C tools/install start` so agents see the change. Use `workshop publish` to create a clean snapshot that excludes local overlays and their bound tools.

`pnpm -C tools/uninstall start` removes installed artifacts and preserves `workshop.db` and `pki/`. Test installation and removal in temporary directories. For initial host configuration run `workshop setup`, then `workshop daemon up` and `workshop open`.
