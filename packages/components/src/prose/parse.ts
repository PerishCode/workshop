import { parselocal, type Localtarget } from "./open";

export type Align = "left" | "center" | "right";

export type Inline =
  | { kind: "text"; text: string }
  | { kind: "strong"; text: string; children?: Inline[] }
  | { kind: "em"; text: string; children?: Inline[] }
  | { kind: "code"; text: string }
  | { kind: "link"; label: string; href: string; local: boolean; target?: Localtarget; children?: Inline[] };

export type Block =
  | { kind: "heading"; level: number; spans: Inline[] }
  | { kind: "paragraph"; spans: Inline[] }
  | { kind: "code"; lang: string; code: string }
  | { kind: "list"; ordered: boolean; items: Inline[][] }
  | { kind: "table"; align: Align[]; head: Inline[][]; rows: Inline[][][] }
  | { kind: "quote"; spans: Inline[] }
  | { kind: "rule" };

const bareurl =
  /https?:\/\/(?:localhost(?::\d+)?|\[[0-9a-fA-F:]+\](?::\d+)?|[a-zA-Z0-9-]+(?:\.[a-zA-Z0-9-]+)+(?::\d+)?)(?:[^\s<>"'`。，、；：？！）（】【》《」「』『“”‘’]*)/gi;
const trailpunct = /[.,;:!?。，、；：？！）】]+$/;
const closepair: Record<string, string> = { ")": "(", "]": "[", "}": "{" };

function countchar(text: string, needle: string): number {
  let total = 0;
  for (let index = 0; index < text.length; index += 1) {
    if (text[index] === needle) total += 1;
  }
  return total;
}

function trimurl(raw: string): string {
  let clean = raw;
  while (clean.length > 0) {
    const stripped = clean.replace(trailpunct, "");
    if (stripped !== clean) {
      clean = stripped;
      continue;
    }
    const last = clean[clean.length - 1];
    const open = closepair[last];
    if (open && countchar(clean, last) > countchar(clean, open)) {
      clean = clean.slice(0, -1);
      continue;
    }
    break;
  }
  return clean;
}

function autolink(out: Inline[], text: string) {
  let cursor = 0;
  bareurl.lastIndex = 0;
  let match = bareurl.exec(text);
  while (match) {
    if (match.index > 0 && /[a-zA-Z0-9]/.test(text[match.index - 1])) {
      match = bareurl.exec(text);
      continue;
    }
    const clean = trimurl(match[0]);
    if (clean.length > 0) {
      if (match.index > cursor) out.push({ kind: "text", text: text.slice(cursor, match.index) });
      out.push({ kind: "link", label: clean, href: clean, local: false });
      cursor = match.index + clean.length;
      bareurl.lastIndex = cursor;
    }
    match = bareurl.exec(text);
  }
  if (cursor < text.length) out.push({ kind: "text", text: text.slice(cursor) });
}

function safeurl(raw: string): { href: string; local: boolean; target?: Localtarget } | null {
  if (/^https?:\/\//i.test(raw)) return { href: raw, local: false };
  const target = parselocal(raw);
  if (target) return { href: raw, local: true, target };
  return null;
}

function pushlink(out: Inline[], label: string, raw: string, depth: number) {
  const found = safeurl(raw);
  if (!found) {
    out.push({ kind: "text", text: label });
    return;
  }
  const nestedchildren = childspans(label, depth);
  if (found.target)
    out.push({ kind: "link", label, href: found.href, local: true, target: found.target, children: nestedchildren });
  else out.push({ kind: "link", label, href: found.href, local: false, children: nestedchildren });
}

function pushcode(out: Inline[], raw: string) {
  const target = parselocal(raw);
  if (target) out.push({ kind: "link", label: raw, href: raw, local: true, target });
  else out.push({ kind: "code", text: raw });
}

function tickclose(text: string, from: number, count = 1): number {
  let index = from;
  while (index < text.length) {
    if (text[index] === "\n") return -1;
    if (text[index] === "`") {
      let run = 0;
      while (text[index + run] === "`") run += 1;
      if (run === count) return index;
      index += run;
      continue;
    }
    index += 1;
  }
  return -1;
}

function markerclose(text: string, from: number, marker: string): number {
  let index = from;
  while (index < text.length) {
    if (text[index] === "\n") return -1;
    if (text[index] === "`") {
      const close = tickclose(text, index + 1);
      if (close === -1) {
        index += 1;
        continue;
      }
      index = close + 1;
      continue;
    }
    if (marker === "*" && text.startsWith("**", index)) {
      index += 2;
      continue;
    }
    if (text.startsWith(marker, index)) return index;
    index += 1;
  }
  return -1;
}

function linkclose(text: string, from: number): { label: string; href: string; end: number } | null {
  let index = from;
  let close = -1;
  while (index < text.length) {
    if (text[index] === "\n") return null;
    if (text[index] === "`") {
      const tick = tickclose(text, index + 1);
      if (tick === -1) {
        index += 1;
        continue;
      }
      index = tick + 1;
      continue;
    }
    if (text[index] === "]" && text[index + 1] === "(") {
      close = index;
      break;
    }
    index += 1;
  }
  if (close === -1) return null;
  index = close + 2;
  const start = index;
  let depth = 0;
  while (index < text.length) {
    const char = text[index];
    if (char === "\n" || /\s/.test(char)) return null;
    if (char === "(") {
      if (depth > 0) return null;
      depth = 1;
    } else if (char === ")") {
      if (depth === 0) return { label: text.slice(from, close), href: text.slice(start, index), end: index + 1 };
      depth = 0;
    }
    index += 1;
  }
  return null;
}

function childspans(text: string, depth: number): Inline[] | undefined {
  if (depth >= 4) return undefined;
  const children = spans(text, depth + 1);
  return children.length === 1 && children[0].kind === "text" ? undefined : children;
}

export function spans(text: string, depth = 0): Inline[] {
  const out: Inline[] = [];
  let plain = 0;
  let index = 0;
  const flush = (end: number) => {
    if (end > plain) autolink(out, text.slice(plain, end));
  };
  while (index < text.length) {
    const char = text[index];
    if (char === "`") {
      let run = 0;
      while (text[index + run] === "`") run += 1;
      const close = tickclose(text, index + run, run);
      if (close !== -1) {
        flush(index);
        pushcode(out, text.slice(index + run, close));
        index = close + run;
        plain = index;
        continue;
      }
    }
    if (text.startsWith("**", index)) {
      const close = markerclose(text, index + 2, "**");
      if (close !== -1) {
        flush(index);
        const inner = text.slice(index + 2, close);
        out.push({ kind: "strong", text: inner, children: childspans(inner, depth) });
        index = close + 2;
        plain = index;
        continue;
      }
    }
    if (char === "[") {
      const link = linkclose(text, index + 1);
      if (link) {
        flush(index);
        pushlink(out, link.label, link.href, depth);
        index = link.end;
        plain = index;
        continue;
      }
    }
    if (char === "*" && text[index + 1] !== "*") {
      const close = markerclose(text, index + 1, "*");
      if (close !== -1 && text[close + 1] !== "*") {
        flush(index);
        const inner = text.slice(index + 1, close);
        out.push({ kind: "em", text: inner, children: childspans(inner, depth) });
        index = close + 1;
        plain = index;
        continue;
      }
    }
    index += 1;
  }
  flush(text.length);
  return out;
}

function closingticks(text: string, from: number, count: number): number {
  let index = from;
  while (index < text.length) {
    if (text[index] !== "`") {
      index += 1;
      continue;
    }
    let run = 0;
    while (index + run < text.length && text[index + run] === "`") run += 1;
    if (run === count) return index + run;
    index += run;
  }
  return -1;
}

function splitrow(line: string): string[] {
  const trimmed = line.trim();
  const cells: string[] = [];
  let current = "";
  let index = 0;
  let leadpipe = false;
  let trailpipe = false;
  while (index < trimmed.length) {
    const char = trimmed[index];
    if (char === "\\" && index + 1 < trimmed.length && (trimmed[index + 1] === "|" || trimmed[index + 1] === "\\")) {
      current += trimmed[index + 1] === "|" ? "|" : "\\\\";
      index += 2;
      continue;
    }
    if (char === "`") {
      let run = 0;
      while (index + run < trimmed.length && trimmed[index + run] === "`") run += 1;
      const close = closingticks(trimmed, index + run, run);
      if (close !== -1) {
        current += trimmed.slice(index, close);
        index = close;
        continue;
      }
      current += trimmed.slice(index, index + run);
      index += run;
      continue;
    }
    if (char === "|") {
      if (index === 0) leadpipe = true;
      if (index === trimmed.length - 1) trailpipe = true;
      cells.push(current);
      current = "";
      index += 1;
      continue;
    }
    current += char;
    index += 1;
  }
  cells.push(current);
  if (leadpipe && cells.length > 1) cells.shift();
  if (trailpipe && cells.length > 1) cells.pop();
  return cells.map((cell) => cell.trim());
}

function cellalign(cell: string): Align | null {
  if (!/^:?-+:?$/.test(cell)) return null;
  const left = cell.startsWith(":");
  const right = cell.endsWith(":");
  if (left && right) return "center";
  if (right) return "right";
  return "left";
}

function parsealign(line: string, count: number): Align[] | null {
  if (!line.includes("|")) return null;
  const cells = splitrow(line);
  if (cells.length !== count) return null;
  const align: Align[] = [];
  for (const cell of cells) {
    const kind = cellalign(cell);
    if (!kind) return null;
    align.push(kind);
  }
  return align;
}

function istable(lines: string[], start: number): boolean {
  if (start + 1 >= lines.length) return false;
  if (!lines[start].includes("|")) return false;
  const head = splitrow(lines[start]);
  return head.length >= 1 && parsealign(lines[start + 1], head.length) !== null;
}

function isblockstart(trimmed: string): boolean {
  if (/^```/.test(trimmed)) return true;
  if (/^#{1,6}\s+/.test(trimmed)) return true;
  if (/^(-{3,}|\*{3,}|_{3,})$/.test(trimmed)) return true;
  if (/^>\s?/.test(trimmed)) return true;
  if (/^([-*+]|\d+\.)\s+/.test(trimmed)) return true;
  return false;
}

function isboundary(lines: string[], index: number) {
  const trimmed = lines[index].trim();
  if (!trimmed) return true;
  if (isblockstart(trimmed)) return true;
  if (istable(lines, index)) return true;
  return false;
}

function readtable(lines: string[], start: number): [Block, number] {
  const header = splitrow(lines[start]);
  const align = parsealign(lines[start + 1], header.length) ?? header.map(() => "left");
  const head = header.map((cell) => spans(cell));
  const rows: Inline[][][] = [];
  let index = start + 2;
  while (index < lines.length) {
    const trimmed = lines[index].trim();
    if (!trimmed || !trimmed.includes("|")) break;
    if (isblockstart(trimmed)) break;
    const raw = splitrow(lines[index]);
    const cells: Inline[][] = [];
    for (let col = 0; col < header.length; col += 1) cells.push(spans(raw[col] ?? ""));
    rows.push(cells);
    index += 1;
  }
  return [{ kind: "table", align, head, rows }, index];
}

function readfence(lines: string[], start: number): [Block, number] {
  const lang = lines[start].trim().slice(3).trim();
  const body: string[] = [];
  let index = start + 1;
  while (index < lines.length && !/^```/.test(lines[index].trim())) {
    body.push(lines[index]);
    index += 1;
  }
  if (index >= lines.length) return readparagraph(lines, start);
  return [{ kind: "code", lang, code: body.join("\n") }, index + 1];
}

function readlist(lines: string[], start: number, ordered: boolean): [Block, number] {
  const pattern = ordered ? /^\s*\d+\.\s+(.*)$/ : /^\s*[-*+]\s+(.*)$/;
  const items: Inline[][] = [];
  let index = start;
  while (index < lines.length) {
    const found = lines[index].match(pattern);
    if (!found) break;
    items.push(spans(found[1]));
    index += 1;
  }
  return [{ kind: "list", ordered, items }, index];
}

function readquote(lines: string[], start: number): [Block, number] {
  const parts: string[] = [];
  let index = start;
  while (index < lines.length && /^>\s?/.test(lines[index].trim())) {
    parts.push(lines[index].trim().replace(/^>\s?/, ""));
    index += 1;
  }
  return [{ kind: "quote", spans: spans(parts.join("\n")) }, index];
}

function readparagraph(lines: string[], start: number): [Block, number] {
  const parts: string[] = [lines[start]];
  let index = start + 1;
  while (index < lines.length && !isboundary(lines, index)) {
    parts.push(lines[index]);
    index += 1;
  }
  return [{ kind: "paragraph", spans: spans(parts.join("\n")) }, index];
}

export function blocks(source: string): Block[] {
  const lines = source.replace(/\r\n?/g, "\n").split("\n");
  const out: Block[] = [];
  let index = 0;
  while (index < lines.length) {
    const trimmed = lines[index].trim();
    if (!trimmed) {
      index += 1;
      continue;
    }
    if (/^```/.test(trimmed)) {
      const [block, next] = readfence(lines, index);
      out.push(block);
      index = next;
      continue;
    }
    const heading = trimmed.match(/^(#{1,4})\s+(.*)$/);
    if (heading) {
      out.push({ kind: "heading", level: heading[1].length, spans: spans(heading[2]) });
      index += 1;
      continue;
    }
    if (/^(-{3,}|\*{3,}|_{3,})$/.test(trimmed)) {
      out.push({ kind: "rule" });
      index += 1;
      continue;
    }
    if (/^>\s?/.test(trimmed)) {
      const [block, next] = readquote(lines, index);
      out.push(block);
      index = next;
      continue;
    }
    if (/^[-*+]\s+/.test(trimmed)) {
      const [block, next] = readlist(lines, index, false);
      out.push(block);
      index = next;
      continue;
    }
    if (/^\d+\.\s+/.test(trimmed)) {
      const [block, next] = readlist(lines, index, true);
      out.push(block);
      index = next;
      continue;
    }
    if (istable(lines, index)) {
      const [block, next] = readtable(lines, index);
      out.push(block);
      index = next;
      continue;
    }
    const [block, next] = readparagraph(lines, index);
    out.push(block);
    index = next;
  }
  return out;
}
