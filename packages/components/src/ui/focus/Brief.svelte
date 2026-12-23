<script lang="ts" module>
export type Provenance = {
  group: string;
  groupid?: string;
  interactionid?: string;
  taskid?: string;
  path?: string;
  scope?: string;
  route?: string;
  reviewed?: boolean;
  task?: string;
};
export type Attachment = {
  id: string;
  name?: string;
  title?: string;
  kind?: string;
  bytes?: number;
  "group_id"?: string;
  preview?: string;
};
</script>

<script lang="ts">
import { extractentities, formatbytes, parsefact, tokenize } from "@workshop/interact";
import type { Entitykind, Factspan, Parsedfact, Priority } from "@workshop/interact";
import type { Sign } from "@workshop/icon";
import Icon from "../mark/Icon.svelte";
import { bindtelemetry } from "../../telemetry";

let {
  provenance,
  title,
  meta,
  countdown,
  priority = "normal",
  note,
  facts = [],
  material,
  onopengroup,
  onmaterial,
}: {
  provenance?: Provenance;
  title?: string;
  meta?: string;
  countdown?: string;
  priority?: Priority;
  note?: string;
  facts?: string[];
  material?: Attachment;
  onopengroup?: () => void;
  onmaterial?: (id: string) => void;
} = $props();

const emit = bindtelemetry();
const icons: Record<Entitykind, Sign> = { issue: "board", pr: "branch", material: "file" };
const clampchars = 140;

let expanded = $state(false);
let visible = $derived(expanded ? facts : facts.slice(0, 3));
let parsed = $derived(visible.map(parsefact));
let hasoverflow = $derived(facts.length > 3 || facts.some((item) => item.length > clampchars || item.includes("\n")));
let togglelabel = $derived(expanded ? "Show less" : facts.length > 3 ? `Show ${facts.length - 3} more` : "Show more");
let entities = $derived(extractentities(title, visible, note));
let trimmednote = $derived(note?.trim() ?? "");
let notespans = $derived(trimmednote ? tokenize(trimmednote) : []);
let hasbar = $derived(Boolean(provenance?.group || provenance?.route || provenance?.task || meta));
let hashead = $derived(Boolean(title || countdown || priority !== "normal"));
let att = $derived.by(() => {
  if (!material) return null;
  const label = material.name || material.title || material.id;
  const size = typeof material.bytes === "number" ? formatbytes(material.bytes) : "";
  const info = [material.kind, size].filter(Boolean).join(" · ");
  const preview = material.preview?.trim() ?? "";
  return { label, info, preview, tip: [label, info, preview].filter(Boolean).join(" · ") };
});

function entityhref(kind: Entitykind, value: string, href?: string) {
  if (href) return href;
  if (kind === "material" && provenance?.groupid) {
    return "#/groups/" + encodeURIComponent(provenance.groupid) + "/materials/" + encodeURIComponent(value);
  }
  return undefined;
}

function opengroup() {
  emit({ component: "Interact", action: "opengroup", label: provenance?.group });
  onopengroup?.();
}

function openmaterial() {
  if (!material) return;
  emit({ component: "Interact", action: "material", label: material.name ?? material.title ?? material.id });
  onmaterial?.(material.id);
}
</script>

{#snippet spans(list: Factspan[])}
  {#each list as item, index (index)}
    {#if item.kind === "code"}
      <code>{item.text}</code>
    {:else}
      {item.text}
    {/if}
  {/each}
{/snippet}

{#snippet sourcepill()}
  {#if provenance?.group && onopengroup}
    <button
      type="button"
      class="group"
      title={provenance.scope || provenance.path || provenance.group}
      onclick={opengroup}
    >
      <Icon name="formation" size={12} />
      <span>{provenance.group}</span>
      <span class="jump" aria-hidden="true">↗</span>
    </button>
  {:else if provenance?.group}
    <span class="group static" title={provenance.scope || provenance.path || provenance.group}>
      <Icon name="formation" size={12} />
      <span>{provenance.group}</span>
    </span>
  {:else if meta}
    <span class="meta">{meta}</span>
  {/if}
{/snippet}

{#snippet provenancebar()}
  <div class="bar">
    {@render sourcepill()}
    {#if provenance?.route}
      <span class="route" data-tone={provenance.reviewed ? "accent" : "neutral"}>{provenance.route}</span>
    {/if}
    {#if provenance?.task}
      <span class="task" title={provenance.task}>
        <Icon name="task" size={12} />
        <span>{provenance.task}</span>
      </span>
    {/if}
  </div>
{/snippet}

{#snippet headline()}
  {#if hashead}
    <div class="head">
      {#if title}
        <strong>{title}</strong>
      {/if}
      {#if priority !== "normal"}
        <span class="badge" data-priority={priority}>{priority}</span>
      {/if}
      {#if countdown}
        <span class="count">{countdown}</span>
      {/if}
    </div>
  {/if}
  {#if provenance?.path && provenance.path !== provenance.group}
    <small class="path">{provenance.path}</small>
  {/if}
{/snippet}

{#snippet chiprow()}
  <div class="chips" aria-label="Referenced entities">
    {#each entities as entity (entity.kind + ":" + entity.value)}
      {@const href = entityhref(entity.kind, entity.value, entity.href)}
      <svelte:element
        this={href ? "a" : "span"}
        class="chip"
        data-kind={entity.kind}
        title={entity.value}
        {href}
        target={href ? "_blank" : undefined}
        rel={href ? "noopener noreferrer" : undefined}
      >
        <Icon name={icons[entity.kind]} size={11} />
        <span>{entity.label}</span>
      </svelte:element>
    {/each}
  </div>
{/snippet}

{#snippet notebanner()}
  <div class="callout" role="note">
    <div class="callouthead">
      <Icon name="secretary" size={13} />
      <span>{provenance?.reviewed ? "秘书处复核" : "Review note"}</span>
    </div>
    <p class="calloutbody">{@render spans(notespans)}</p>
  </div>
{/snippet}

{#snippet attachpill()}
  <Icon name="clip" size={12} />
  <span class="attachname">{att!.label}</span>
  {#if att!.info}
    <span class="attachmeta">{att!.info}</span>
  {/if}
  {#if att!.preview}
    <span class="attachpreview">{att!.preview}</span>
  {/if}
{/snippet}

{#snippet factrow(item: Parsedfact)}
  <li class="fact" data-tone={item.tone}>
    {#if item.tag}
      <span class="tag" data-tone={item.tone}>{item.tag}</span>
    {/if}
    {#if item.spans.length}
      <span class="body" class:clamped={!expanded}>{@render spans(item.spans)}</span>
    {/if}
  </li>
{/snippet}

{#snippet factlist()}
  <ul class="facts" data-clamped={expanded ? "false" : "true"}>
    {#each parsed as item, index (index)}
      {@render factrow(item)}
    {/each}
  </ul>
  {#if hasoverflow}
    <button type="button" class="toggle" aria-expanded={expanded} onclick={() => (expanded = !expanded)}>
      {togglelabel}
    </button>
  {/if}
{/snippet}

<header class="brief">
  {#if hasbar}
    {@render provenancebar()}
  {/if}
  {@render headline()}
  {#if att && onmaterial}
    <button type="button" class="attach" title={att.tip} onclick={openmaterial}>{@render attachpill()}</button>
  {:else if att}
    <span class="attach" title={att.tip}>{@render attachpill()}</span>
  {/if}
  {#if entities.length}
    {@render chiprow()}
  {/if}
  {#if trimmednote}
    {@render notebanner()}
  {/if}
  {#if parsed.length}
    {@render factlist()}
  {/if}
</header>

<style>
@layer component {
  :is(.brief, .bar, .head, .head strong, .body) {
    min-width: 0;
  }
  :is(.brief, .callout, .facts) {
    display: grid;
  }
  :is(.bar, .chips, .fact) {
    display: flex;
    flex-wrap: wrap;
  }
  .head {
    display: flex;
    gap: var(--gap);
  }
  :is(.bar, .head) {
    align-items: center;
  }
  .brief {
    gap: 0.45rem;
  }
  .bar {
    gap: 0.35rem;
    padding-bottom: 0.4rem;
    border-bottom: var(--stroke) solid var(--seam);
  }
  :is(.calloutbody, .facts) {
    margin: 0;
  }
  :is(.group, .route, .task, .chip, .tag, .attach, .callouthead) {
    display: inline-flex;
    align-items: center;
    gap: 0.28rem;
  }
  :is(.group, .route, .task, .chip, .tag, .attach) {
    border-radius: var(--pill);
    line-height: 1.35;
  }
  .brief :is(.group, .route, .task, .chip, .tag, .attach, .meta, .path, .callouthead, .badge, .count, .toggle) {
    font-size: var(--small);
  }
  :is(.group, .route, .badge, .chip, .attachname, .toggle) {
    font-weight: 600;
  }
  :is(.group, .route, .task, .attach) {
    max-width: 100%;
  }
  :is(button.group, a.chip, button.attach, .toggle) {
    cursor: pointer;
  }
  :is(button.group, a.chip) {
    transition:
      background-color var(--motion),
      border-color var(--motion);
  }
  :is(.task, .meta, .path, .count, .attachmeta, .attachpreview) {
    color: var(--muted);
  }
  :is(.jump, .route[data-tone="accent"], .toggle) {
    color: var(--accent);
  }
  :is(.group, .head strong, .tag) {
    color: var(--bright);
  }
  :is(button.group:hover, button.attach:hover) {
    border-color: var(--accent);
  }
  .group {
    gap: 0.32rem;
    padding: 0.16rem 0.52rem;
    border: var(--stroke) solid color-mix(in srgb, var(--accent) 44%, var(--edge));
    background: color-mix(in srgb, var(--accent) 14%, var(--surface));
  }
  button.group:hover {
    background: color-mix(in srgb, var(--accent) 24%, var(--surface));
  }
  .route {
    color: var(--ink);
  }
  .route,
  .task {
    gap: 0.25rem;
    padding: 0.12rem 0.45rem;
    border: var(--stroke) solid var(--edge);
    background: var(--panel);
  }
  .route[data-tone="accent"] {
    border-color: color-mix(in srgb, var(--accent) 36%, var(--edge));
    background: color-mix(in srgb, var(--accent) 10%, var(--surface));
  }
  .task {
    font-weight: 500;
  }
  :is(.task span, .group span, .attachname, .attachpreview) {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  :is(.task span, .group span, .attachname, .attachpreview, .count, .attachmeta, .tag) {
    white-space: nowrap;
  }
  .head strong {
    flex: 1;
  }
  .badge {
    padding: 0 0.4rem;
    border-radius: var(--pill);
    text-transform: uppercase;
    color: var(--warn);
    border: var(--stroke) solid var(--warn);
  }
  .badge[data-priority="critical"] {
    color: var(--danger);
    border-color: var(--danger);
  }
  .chips {
    gap: 0.3rem;
  }
  :is(.chip, .attach, code) {
    border: var(--stroke) solid var(--rim);
    background: var(--code);
    color: var(--bright);
  }
  :is(.chip, .count, .attachmeta, code) {
    font-family: var(--mono);
  }
  .chip {
    padding: 0.1rem 0.45rem;
  }
  .chip[data-kind="issue"] {
    --tint: var(--accent);
  }
  .chip[data-kind="pr"] {
    --tint: var(--ok);
  }
  .chip[data-kind="issue"],
  .chip[data-kind="pr"] {
    border-color: color-mix(in srgb, var(--tint) 40%, var(--edge));
    background: color-mix(in srgb, var(--tint) 11%, var(--surface));
    color: var(--tint);
  }
  a.chip {
    text-decoration: none;
  }
  a.chip:hover {
    border-color: var(--tint, var(--accent));
    background: color-mix(in srgb, var(--tint, var(--accent)) 18%, var(--surface));
  }
  a.chip:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  :is(.callout, .fact, .toggle) {
    border-radius: var(--radius);
  }
  .callout {
    gap: 0.25rem;
    padding: 0.45rem 0.65rem;
    border: var(--stroke) solid color-mix(in srgb, var(--warn) 34%, var(--edge));
    border-inline-start: 3px solid var(--warn);
    background: color-mix(in srgb, var(--warn) 10%, var(--surface));
  }
  .callouthead {
    color: var(--warn);
    letter-spacing: 0.02em;
  }
  :is(.callouthead, .jump, .tag) {
    font-weight: 700;
  }
  :is(.calloutbody, .fact) {
    color: var(--ink);
    line-height: var(--lead);
  }
  .facts {
    list-style: none;
    padding: 0;
    gap: 0.32rem;
  }
  .fact {
    align-items: baseline;
    gap: 0.38rem;
    padding: 0.24rem 0.45rem;
    border-inline-start: 2px solid var(--edge);
    background: color-mix(in srgb, var(--panel) 55%, transparent);
  }
  .tag {
    padding: 0.04rem 0.4rem;
    border: var(--stroke) solid var(--rim);
    background: var(--panel);
    line-height: 1.4;
  }
  .tag[data-tone] {
    color: var(--tint, var(--bright));
    border-color: color-mix(in srgb, var(--tint, var(--rim)) 44%, var(--edge));
    background: color-mix(in srgb, var(--tint, var(--panel)) 14%, var(--surface));
  }
  [data-tone="danger"] {
    --tint: var(--danger);
  }
  [data-tone="warn"] {
    --tint: var(--warn);
  }
  [data-tone="ok"] {
    --tint: var(--ok);
  }
  .fact[data-tone] {
    border-inline-start-color: var(--tint, var(--edge));
    background: color-mix(in srgb, var(--tint, transparent) 8%, var(--surface));
  }
  .body {
    flex: 1 1 12rem;
  }
  .clamped {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .attach,
  .toggle {
    justify-self: start;
  }
  .attach {
    gap: 0.35rem;
    padding: 0.2rem 0.55rem;
  }
  button.attach:hover,
  .toggle:hover {
    background: var(--hover);
  }
  .attachpreview {
    max-width: 14rem;
  }
  .toggle {
    padding: 0.08rem 0.35rem;
    border: 0;
    background: transparent;
  }
  code {
    padding: 0.04rem 0.32rem;
    border-radius: 0.25rem;
    border-color: var(--edge);
    font-size: 0.92em;
  }
}
</style>
