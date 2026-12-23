export type Entitykind = "issue" | "pr" | "material";

export type Entity = {
  kind: Entitykind;
  label: string;
  value: string;
  href?: string;
};

export type Facttone = "danger" | "warn" | "ok" | "info";

export type Factspan = {
  kind: "text" | "code";
  text: string;
};

export type Parsedfact = {
  raw: string;
  tag?: string;
  tone: Facttone;
  spans: Factspan[];
};

type Spanmatch = {
  start: number;
  end: number;
  text: string;
};

type Entitymatch = {
  start: number;
  end: number;
  key: string;
  entity: Entity;
};

const ignored = new Set([
  "UTF-8",
  "UTF-16",
  "UTF-32",
  "SHA-1",
  "SHA-256",
  "SHA-512",
  "ISO-8601",
  "RFC-3339",
  "AES-128",
  "AES-256",
  "HTTP-2",
  "HTTP-3",
]);

const schemes = /^(?:https?|ftp|mailto|file|wss?|ssh|tel)$/i;
const dangerword = /\b(?:red|blocker|blocked|risk|error|fail|failed|critical|urgent|danger)\b/i;
const dangerzh = /高危|阻塞|卡点|风险|失败|异常|危险/;
const warnword = /\b(?:amber|warn|warning|caution|pending|stale|limit|degraded)\b/i;
const warnzh = /注意|待定|待确认|限制|降级|警告/;
const okword = /\b(?:green|ok|pass|passed|verified|ready|done)\b/i;
const okzh = /通过|已验绿|验绿|完成|放行|就绪/;

const prpattern = /\b[a-z0-9][a-z0-9._-]*\/[a-z0-9][a-z0-9._-]*#\d+\b/gi;
const issuepattern = /(?<![A-Za-z0-9-])([A-Z][A-Z0-9]{0,9}-\d+)(?![A-Za-z0-9-])/g;
const matmarked =
  /\b(?:material|mat)(?:\s*[:=#]\s*|\s+)([0-9a-f]{8}(?:-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})?|[0-9a-f]{8,36})\b/gi;
const shamarked = /\b(?:commit|sha)(?:\s*[:=#]\s*|\s+)([0-9a-f]{7,40})\b/gi;
const uuidpattern = /\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b/gi;
const hexpattern = /(?<![A-Za-z0-9_-])(?=[0-9a-f]*[0-9])(?=[0-9a-f]*[a-f])[0-9a-f]{7,12}(?![A-Za-z0-9_-])/g;
const urlpattern = /https:\/\/[^\s<>'"`。，、；：？！）（】【》《」「』『“”‘’]+/gi;
const pairpattern =
  /(?<![?&=/A-Za-z0-9_.:-])([A-Za-z][A-Za-z0-9_.-]{0,23}=[A-Za-z0-9._:/-]{1,40})(?![A-Za-z0-9_./:-])/g;
const tickpattern = /`([^`\n]+)`/g;

function facttone(text: string): Facttone {
  if (dangerword.test(text) || dangerzh.test(text)) return "danger";
  if (warnword.test(text) || warnzh.test(text)) return "warn";
  if (okword.test(text) || okzh.test(text)) return "ok";
  return "info";
}

function collectentities(text: string): Entitymatch[] {
  const hits: Entitymatch[] = [];
  const urls = [...text.matchAll(urlpattern)].map((match) => match[0]);
  const href = urls.length === 1 ? urls[0] : undefined;
  for (const match of text.matchAll(prpattern)) {
    const value = match[0];
    const start = match.index ?? 0;
    hits.push({
      start,
      end: start + value.length,
      key: "pr:" + value.toLowerCase(),
      entity: { kind: "pr", label: value, value, href },
    });
  }
  for (const match of text.matchAll(matmarked)) {
    const value = match[1];
    const start = match.index ?? 0;
    const label = "mat · " + value.slice(0, 8);
    hits.push({
      start,
      end: start + match[0].length,
      key: "material:" + value.toLowerCase(),
      entity: { kind: "material", label, value },
    });
  }
  for (const match of text.matchAll(shamarked)) {
    const value = match[1];
    const start = match.index ?? 0;
    const label = "sha · " + value.slice(0, 8);
    hits.push({
      start,
      end: start + match[0].length,
      key: "material:" + value.toLowerCase(),
      entity: { kind: "material", label, value },
    });
  }
  for (const match of text.matchAll(uuidpattern)) {
    const value = match[0];
    const start = match.index ?? 0;
    const label = "mat · " + value.slice(0, 8);
    hits.push({
      start,
      end: start + value.length,
      key: "material:" + value.toLowerCase(),
      entity: { kind: "material", label, value },
    });
  }
  for (const match of text.matchAll(issuepattern)) {
    const value = match[1];
    if (ignored.has(value)) continue;
    const start = match.index ?? 0;
    hits.push({
      start,
      end: start + value.length,
      key: "issue:" + value,
      entity: { kind: "issue", label: value, value, href },
    });
  }
  return hits.sort((a, b) => a.start - b.start || b.end - a.end);
}

export function extractentities(title?: string, facts: string[] = [], note?: string | null, limit = 6): Entity[] {
  const sources = [title ?? "", ...facts, note ?? ""];
  const seen = new Set<string>();
  const out: Entity[] = [];
  for (const source of sources) {
    if (!source) continue;
    let cursor = 0;
    for (const hit of collectentities(source)) {
      if (hit.start < cursor) continue;
      cursor = hit.end;
      if (seen.has(hit.key)) continue;
      seen.add(hit.key);
      out.push(hit.entity);
      if (out.length >= limit) return out;
    }
  }
  return out;
}

function collectspans(text: string): Spanmatch[] {
  const hits: Spanmatch[] = [];
  for (const match of text.matchAll(tickpattern)) {
    const start = match.index ?? 0;
    hits.push({ start, end: start + match[0].length, text: match[1] });
  }
  for (const match of text.matchAll(prpattern)) {
    const start = match.index ?? 0;
    hits.push({ start, end: start + match[0].length, text: match[0] });
  }
  for (const match of text.matchAll(issuepattern)) {
    const value = match[1];
    if (ignored.has(value)) continue;
    const start = match.index ?? 0;
    hits.push({ start, end: start + value.length, text: value });
  }
  for (const match of text.matchAll(pairpattern)) {
    const start = match.index ?? 0;
    hits.push({ start, end: start + match[1].length, text: match[1] });
  }
  for (const match of text.matchAll(hexpattern)) {
    const start = match.index ?? 0;
    hits.push({ start, end: start + match[0].length, text: match[0] });
  }
  return hits.sort((a, b) => a.start - b.start || b.end - a.end);
}

export function tokenize(text: string): Factspan[] {
  if (!text) return [];
  const spans: Factspan[] = [];
  let cursor = 0;
  for (const hit of collectspans(text)) {
    if (hit.start < cursor) continue;
    if (hit.start > cursor) spans.push({ kind: "text", text: text.slice(cursor, hit.start) });
    spans.push({ kind: "code", text: hit.text });
    cursor = hit.end;
  }
  if (cursor < text.length) spans.push({ kind: "text", text: text.slice(cursor) });
  return spans;
}

function splitprefix(text: string): { tag?: string; body: string; tone: Facttone } {
  const cn = /^【([^】]{1,24})】\s*(.*)$/s.exec(text);
  if (cn) {
    const tag = cn[1].trim();
    return { tag, body: cn[2].trim(), tone: facttone(tag) };
  }
  const sq = /^\[([^\]]{1,24})\]\s*(.*)$/s.exec(text);
  if (sq) {
    const tag = sq[1].trim();
    return { tag, body: sq[2].trim(), tone: facttone(tag) };
  }
  const kv = /^([A-Za-z][A-Za-z0-9_.-]{0,23})=(\S+)(?:\s+(.*))?$/s.exec(text);
  if (kv) {
    const tag = kv[1] + "=" + kv[2];
    return { tag, body: (kv[3] ?? "").trim(), tone: facttone(kv[1] + " " + kv[2]) };
  }
  const colon = /^([^\s:/][^:：]{0,23})(?:：\s*|:\s+)(.+)$/s.exec(text);
  if (colon) {
    const tag = colon[1].trim();
    const body = colon[2].trim();
    if (!schemes.test(tag) && !/^\d+$/.test(tag) && !body.startsWith("//")) {
      return { tag, body, tone: facttone(tag) };
    }
  }
  return { body: text, tone: "info" };
}

export function parsefact(raw: string): Parsedfact {
  const trimmed = raw.trim();
  const { tag, body, tone } = splitprefix(trimmed);
  return { raw, tag, tone, spans: tokenize(body) };
}

export function formatbytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  if (bytes < 1024) return Math.round(bytes) + " B";
  if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(bytes < 10240 ? 1 : 0) + " KB";
  return (bytes / (1024 * 1024)).toFixed(1) + " MB";
}
