export type Listitem = { indent: string; marker: string; number?: number; content: string; start: number; end: number };
export function item(line: string): Listitem | undefined {
  const match = /^( *)(?:(\d+)\.|([-*]))[ \t]+(.*)$/.exec(line);
  if (!match) return undefined;
  return {
    indent: match[1],
    marker: match[3] ?? ".",
    number: match[2] ? Number(match[2]) : undefined,
    content: match[4],
    start: match[1].length,
    end: line.length,
  };
}
function lines(value: string) {
  return value.split("\n");
}
export function unlist(value: string, cursor: number): { value: string; cursor: number } | undefined {
  const start = value.slice(0, cursor).lastIndexOf("\n") + 1,
    before = value.slice(start, cursor),
    parsed = item(before);
  if (!parsed || parsed.content !== "") return undefined;
  return { value: value.slice(0, start) + value.slice(cursor), cursor: start };
}
export function continuation(value: string, cursor: number): { value: string; cursor: number } | undefined {
  const before = value.slice(0, cursor),
    start = before.lastIndexOf("\n") + 1,
    current = before.slice(start),
    parsed = item(current);
  if (!parsed) return undefined;
  if (!parsed.content.trim()) {
    const next = value.slice(cursor),
      updated = value.slice(0, start) + value.slice(cursor);
    return { value: updated, cursor: start };
  }
  const prefix =
    parsed.number === undefined
      ? parsed.indent + parsed.marker + " "
      : parsed.indent + String(nextnumber(value, parsed, start)) + ". ";
  const updated = value.slice(0, cursor) + "\n" + prefix + value.slice(cursor);
  return { value: updated, cursor: cursor + prefix.length + 1 };
}
function nextnumber(value: string, current: Listitem, start: number) {
  const all = lines(value),
    index = value.slice(0, start).split("\n").length - 1;
  let number = (current.number ?? 0) + 1;
  for (let at = index + 1; at < all.length; at++) {
    const parsed = item(all[at]);
    if (!parsed || parsed.indent !== current.indent || parsed.number === undefined) break;
    if (parsed.number >= number) number = parsed.number + 1;
  }
  return number;
}
export function indent(value: string, cursor: number, outdent = false): { value: string; cursor: number } | undefined {
  const before = value.slice(0, cursor),
    start = before.lastIndexOf("\n") + 1,
    line = before.slice(start),
    parsed = item(line);
  if (!parsed) return undefined;
  const shift = outdent ? (parsed.indent.endsWith("  ") ? -2 : -parsed.indent.length) : 2;
  if (!shift) return { value, cursor };
  const next = Math.max(0, parsed.indent.length + shift),
    updatedline = " ".repeat(next) + line.slice(parsed.indent.length),
    updated = value.slice(0, start) + updatedline + value.slice(start + line.length);
  return { value: updated, cursor: cursor + next - parsed.indent.length };
}
function echo(line: string) {
  const parsed = item(line);
  if (!parsed) return line;
  const marker = parsed.number === undefined ? "•" : parsed.number + ".";
  return " ".repeat(parsed.indent.length) + marker + " " + parsed.content;
}
export function mirror(value: string) {
  return lines(value).map(echo).join("\n");
}
