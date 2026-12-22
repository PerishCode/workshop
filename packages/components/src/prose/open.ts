export type Localtarget = {
  path: string;
  line?: number;
  col?: number;
  reveal?: boolean;
};

export type Localopener = (target: Localtarget) => void | Promise<void>;

const noop: Localopener = () => {};
let opener: Localopener = noop;

const rootprefix = /^\/(Users|home|tmp|var|private|opt|etc|Volumes|Applications|Library|System|usr|bin|sbin|dev)\//;
const badchars = /[\s"'`<>|*?(){}[\]=;,:!#]/;
const extpattern = /^[^.].*\.[a-zA-Z][a-zA-Z0-9]{0,11}$/;
const hashloc = /#L(\d+)(?:C(\d+))?(?:-L?\d+(?:C\d+)?)?$/i;
const colonloc = /:(\d+)(?::(\d+))?$/;

function splitloc(raw: string): { body: string; line?: number; col?: number } {
  const hash = raw.match(hashloc);
  if (hash) {
    const line = Number(hash[1]);
    const col = hash[2] ? Number(hash[2]) : undefined;
    return {
      body: raw.slice(0, hash.index),
      ...(line > 0 ? { line } : {}),
      ...(col && col > 0 ? { col } : {}),
    };
  }
  const colon = raw.match(colonloc);
  if (colon) {
    const line = Number(colon[1]);
    const col = colon[2] ? Number(colon[2]) : undefined;
    return {
      body: raw.slice(0, colon.index),
      ...(line > 0 ? { line } : {}),
      ...(col && col > 0 ? { col } : {}),
    };
  }
  return { body: raw };
}

function decodepath(raw: string): string {
  try {
    return decodeURIComponent(raw);
  } catch {
    return raw;
  }
}

function hasext(path: string): boolean {
  const slash = path.lastIndexOf("/");
  const base = slash >= 0 ? path.slice(slash + 1) : path;
  return extpattern.test(base);
}

function buildtarget(path: string, line?: number, col?: number): Localtarget {
  return {
    path,
    ...(line !== undefined ? { line } : {}),
    ...(col !== undefined ? { col } : {}),
  };
}

export function parselocal(raw: string): Localtarget | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const { body, line, col } = splitloc(trimmed);
  if (!body) return null;
  if (/^file:\/\//i.test(body)) {
    let rest = body.slice(7);
    if (/^localhost\//i.test(rest)) rest = rest.slice(9);
    if (!rest.startsWith("/") && !rest.startsWith("~/")) return null;
    const decoded = decodepath(rest);
    if (!decoded || decoded === "/") return null;
    return buildtarget(decoded, line, col);
  }
  if (badchars.test(body) || body.startsWith("-") || body.includes("//")) return null;
  if (body.startsWith("~/")) return body.length > 2 ? buildtarget(body, line, col) : null;
  if (body.startsWith("/")) {
    if (body.length <= 1) return null;
    if (rootprefix.test(body) || hasext(body)) return buildtarget(body, line, col);
    return null;
  }
  if (body.includes("/") && hasext(body)) return buildtarget(body, line, col);
  return null;
}

export function setopener(next: Localopener | null) {
  opener = next ?? noop;
}

export function openlocal(target: Localtarget): Promise<void> {
  try {
    return Promise.resolve(opener(target)).then(
      () => {},
      () => {},
    );
  } catch {
    return Promise.resolve();
  }
}
