<script lang="ts" module>
import { openlocal, parselocal } from "../../prose/open";
import type { Inline } from "../../prose/parse";

export type Linknode = Extract<Inline, { kind: "link" }>;
type Nestednode = Extract<Inline, { kind: "strong" | "em" | "link" }>;

export function reftitle(node: Linknode): string {
  return `${node.href} · Alt/Shift+Click to reveal`;
}

export function tapext(event: Pick<MouseEvent, "stopPropagation">) {
  event.stopPropagation();
}

export function taplocal(event: Pick<MouseEvent, "stopPropagation" | "altKey" | "shiftKey">, node: Linknode) {
  event.stopPropagation();
  const base = node.target ?? parselocal(node.href);
  if (!base) return;
  const reveal = event.altKey || event.shiftKey;
  void openlocal(reveal ? { ...base, reveal: true } : base);
}
</script>

<script lang="ts">
import { blocks, type Align, type Block } from "../../prose/parse";
import Icon from "./Icon.svelte";

let {
  text = "",
}: {
  text?: string;
} = $props();

let copied = $state(-1);
let timer: ReturnType<typeof setTimeout> | undefined;
let items = $derived(blocks(text));

$effect(() => () => {
  if (timer) clearTimeout(timer);
});

async function copycode(event: MouseEvent, idx: number, code: string) {
  event.stopPropagation();
  try {
    await navigator.clipboard?.writeText(code);
  } catch {
    return;
  }
  copied = idx;
  if (timer) clearTimeout(timer);
  timer = setTimeout(() => {
    copied = -1;
    timer = undefined;
  }, 1500);
}
</script>

{#snippet localref(node: Linknode)}
  <button type="button" class="ref" title={reftitle(node)} onclick={(e) => taplocal(e, node)}>{node.label}</button>
{/snippet}

{#snippet richref(node: Linknode)}
  <button type="button" class="ref" title={reftitle(node)} onclick={(e) => taplocal(e, node)}>
    {@render inline(node)}
  </button>
{/snippet}

{#snippet inline(node: Nestednode)}
  {#if node.children}
    {@render run(node.children)}
  {:else if node.kind === "link"}
    {node.label}
  {:else}
    {node.text}
  {/if}
{/snippet}

{#snippet run(nodes: Inline[])}
  {#each nodes as node}
    {#if node.kind === "strong"}
      {#if node.children}
        <strong>{@render inline(node)}</strong>
      {:else}
        <strong>{node.text}</strong>
      {/if}
    {:else if node.kind === "em"}
      {#if node.children}
        <em>{@render inline(node)}</em>
      {:else}
        <em>{node.text}</em>
      {/if}
    {:else if node.kind === "code"}
      <code>{node.text}</code>
    {:else if node.kind === "link" && node.local}
      {#if node.children}
        {@render richref(node)}
      {:else}
        {@render localref(node)}
      {/if}
    {:else if node.kind === "link"}
      {#if node.children}
        <a href={node.href} target="_blank" rel="noopener noreferrer" onclick={tapext}>{@render inline(node)}</a>
      {:else}
        <a href={node.href} target="_blank" rel="noopener noreferrer" onclick={tapext}>{node.label}</a>
      {/if}
    {:else}
      {node.text}
    {/if}
  {/each}
{/snippet}

{#snippet heading(block: Extract<Block, { kind: "heading" }>)}
  {#if block.level === 1}
    <h1>{@render run(block.spans)}</h1>
  {:else if block.level === 2}
    <h2>{@render run(block.spans)}</h2>
  {:else if block.level === 3}
    <h3>{@render run(block.spans)}</h3>
  {:else}
    <h4>{@render run(block.spans)}</h4>
  {/if}
{/snippet}

{#snippet list(block: Extract<Block, { kind: "list" }>)}
  {#if block.ordered}
    <ol>
      {#each block.items as item}
        <li>{@render run(item)}</li>
      {/each}
    </ol>
  {:else}
    <ul>
      {#each block.items as item}
        <li>{@render run(item)}</li>
      {/each}
    </ul>
  {/if}
{/snippet}

{#snippet rowcells(row: Inline[][], align: Align[], header: boolean)}
  <tr>
    {#each row as cell, col}
      {#if header}
        <th data-align={align[col] ?? "left"}>{@render run(cell)}</th>
      {:else}
        <td data-align={align[col] ?? "left"}>{@render run(cell)}</td>
      {/if}
    {/each}
  </tr>
{/snippet}

{#snippet bodyrows(rows: Inline[][][], align: Align[])}
  {#if rows.length > 0}
    <tbody>
      {#each rows as row}
        {@render rowcells(row, align, false)}
      {/each}
    </tbody>
  {/if}
{/snippet}

{#snippet grid(block: Extract<Block, { kind: "table" }>)}
  <div class="tablewrap">
    <table>
      <thead>
        {@render rowcells(block.head, block.align, true)}
      </thead>
      {@render bodyrows(block.rows, block.align)}
    </table>
  </div>
{/snippet}

{#snippet codeblock(code: string, idx: number)}
  <div class="codeblock">
    <button
      type="button"
      class="copybtn"
      data-copied={copied === idx ? "true" : undefined}
      aria-label={copied === idx ? "Copied code" : "Copy code"}
      title={copied === idx ? "Copied" : "Copy code"}
      onclick={(e) => void copycode(e, idx, code)}
    >
      <Icon name={copied === idx ? "check" : "copy"} size={13} />
    </button>
    <pre><code>{code}</code></pre>
  </div>
{/snippet}

<div class="prose">
  {#each items as block, idx}
    {#if block.kind === "heading"}
      {@render heading(block)}
    {:else if block.kind === "paragraph"}
      <p>{@render run(block.spans)}</p>
    {:else if block.kind === "code"}
      {@render codeblock(block.code, idx)}
    {:else if block.kind === "list"}
      {@render list(block)}
    {:else if block.kind === "table"}
      {@render grid(block)}
    {:else if block.kind === "quote"}
      <blockquote>{@render run(block.spans)}</blockquote>
    {:else if block.kind === "rule"}
      <hr>
    {/if}
  {/each}
</div>

<style>
@layer component {
  .prose {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.55rem;
    min-width: 0;
    line-height: 1.62;
    color: var(--ink);
    word-break: break-word;
  }
  p,
  h1,
  h2,
  h3,
  h4,
  ul,
  ol,
  pre,
  blockquote {
    margin: 0;
  }
  p,
  blockquote {
    white-space: pre-wrap;
  }
  h1,
  h2,
  h3,
  h4 {
    color: var(--bright);
    font-weight: 600;
    letter-spacing: -0.01em;
    margin-top: 0.2rem;
  }
  h1 {
    font-size: 1rem;
  }
  h2 {
    font-size: 0.92rem;
  }
  h3,
  h4 {
    font-size: 0.84rem;
  }
  ul,
  ol {
    display: grid;
    gap: 0.28rem;
    padding-inline-start: 1.25rem;
  }
  li {
    white-space: pre-wrap;
  }
  strong {
    color: var(--bright);
    font-weight: 600;
  }
  code {
    font-family: var(--mono);
    font-size: 0.85em;
    padding: 0.08rem 0.34rem;
    border-radius: 0.28rem;
    background: var(--code);
    border: var(--stroke) solid var(--edge);
    color: var(--bright);
  }
  strong code {
    background: var(--panel);
    color: var(--bright);
    font-weight: 600;
  }
  strong a {
    font-weight: 600;
  }
  button.ref {
    display: inline;
    font-family: var(--mono);
    font-size: 0.85em;
    line-height: inherit;
    padding: 0.08rem 0.34rem;
    margin: 0;
    border-radius: 0.28rem;
    background: var(--code);
    border: var(--stroke) solid var(--edge);
    color: var(--accent);
    cursor: pointer;
    text-align: start;
    white-space: normal;
    word-break: break-word;
    transition:
      background-color var(--motion),
      border-color var(--motion);
  }
  button.ref:hover {
    background: var(--hover);
    border-color: var(--rim);
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  button.ref:focus-visible {
    outline: 2px solid var(--ring);
    outline-offset: 1px;
  }
  .codeblock {
    position: relative;
    min-width: 0;
  }
  .copybtn {
    position: absolute;
    top: 0.42rem;
    inset-inline-end: 0.42rem;
    z-index: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1.55rem;
    height: 1.55rem;
    padding: 0;
    border-radius: var(--radius);
    border: var(--stroke) solid var(--welledge);
    background: color-mix(in srgb, var(--well) 84%, var(--surface));
    color: var(--wellmuted);
    opacity: 0.55;
    cursor: pointer;
    transition:
      opacity var(--motion),
      color var(--motion),
      border-color var(--motion),
      background-color var(--motion);
  }
  .codeblock:hover .copybtn,
  .copybtn:hover,
  .copybtn:focus-visible {
    opacity: 1;
    color: var(--onwell);
    border-color: var(--rim);
    background: var(--surface);
  }
  .copybtn:focus-visible {
    outline: 2px solid var(--ring);
    outline-offset: 1px;
  }
  .copybtn[data-copied="true"] {
    color: var(--ok);
    border-color: var(--ok);
    opacity: 1;
  }
  pre {
    padding: 0.7rem 0.85rem;
    padding-inline-end: 2.2rem;
    border-radius: var(--radius);
    background: var(--well);
    color: var(--onwell);
    border: var(--stroke) solid var(--welledge);
    overflow-x: auto;
    line-height: 1.5;
  }
  pre code {
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--onwell);
    font-size: var(--small);
    white-space: pre;
  }
  blockquote {
    padding: 0.2rem 0 0.2rem 0.75rem;
    border-inline-start: 2px solid var(--accent);
    color: var(--muted);
  }
  hr {
    width: 100%;
    height: var(--stroke);
    border: 0;
    background: var(--seam);
    margin: 0.15rem 0;
  }
  a {
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .tablewrap {
    max-width: 100%;
    min-width: 0;
    overflow-x: auto;
    border: var(--stroke) solid var(--edge);
    border-radius: var(--radius);
    background: var(--surface);
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--small);
    line-height: 1.48;
  }
  th,
  td {
    padding: 0.42rem 0.65rem;
    text-align: start;
    vertical-align: top;
    border-bottom: var(--stroke) solid var(--seam);
  }
  th + th,
  td + td {
    border-inline-start: var(--stroke) solid var(--seam);
  }
  th {
    color: var(--bright);
    font-weight: 600;
    background: var(--panel);
    white-space: nowrap;
  }
  thead th {
    border-bottom: var(--stroke) solid var(--edge);
  }
  table:not(:has(tbody)) thead th {
    border-bottom: 0;
  }
  th[data-align="left"],
  td[data-align="left"] {
    text-align: left;
  }
  th[data-align="center"],
  td[data-align="center"] {
    text-align: center;
  }
  th[data-align="right"],
  td[data-align="right"] {
    text-align: right;
  }
  tbody tr:hover {
    background: var(--hover);
  }
  tbody tr:last-child td {
    border-bottom: 0;
  }
}
</style>
