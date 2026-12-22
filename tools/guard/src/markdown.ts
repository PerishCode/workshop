export type Frontmatter = Record<string, string>;

export function frontmatter(text: string): Frontmatter | null {
  const rows = text.split("\n");
  if (rows[0]?.trim() !== "---") return null;
  const end = rows.findIndex((row, index) => index > 0 && row.trim() === "---");
  if (end === -1) return null;
  const fields: Frontmatter = {};
  for (const row of rows.slice(1, end)) {
    const match = /^([A-Za-z0-9_-]+):\s*(.*)$/.exec(row);
    if (match) fields[match[1]] = match[2].trim().replace(/^["']|["']$/g, "");
  }
  return fields;
}

export function links(text: string): string[] {
  const out: string[] = [];
  for (const match of text.matchAll(/\[[^\]]*\]\(([^)\s]+)\)/g)) {
    const target = match[1];
    if (/^[a-z][a-z0-9+.-]*:/i.test(target) || target.startsWith("#") || target.startsWith("{{")) continue;
    out.push(target.split("#")[0]);
  }
  return out;
}

export function lines(text: string): number {
  if (text === "") return 0;
  return text.endsWith("\n") ? text.split("\n").length - 1 : text.split("\n").length;
}
