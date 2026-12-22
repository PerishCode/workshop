import path from "node:path";
export { agents, inside, state } from "./paths.js";

export const placeholder = /\{\{script:([a-z][a-z0-9]*)\}\}/g;

export const hardcoded = /(?:^|[\s(`'"])(?:\.\.?\/)*scripts\/[a-z]/;

export function entry(tool: string): string {
  return `scripts/${tool}/bin/${tool}.mjs`;
}

export function scripts(text: string): string[] {
  return [...text.matchAll(placeholder)].map((match) => match[1]);
}

export function render(text: string, file: string, known: ReadonlySet<string>): string {
  const depth = path.posix.relative(path.posix.dirname(file), ".") || ".";
  const swap = (chunk: string, code: boolean) =>
    chunk.replace(placeholder, (match, tool: string) => {
      if (!known.has(tool)) throw new Error(`${file}: no tool "${tool}" is bound to this skill`);
      return code ? entry(tool) : path.posix.join(depth, entry(tool));
    });
  let fenced = false;
  return text
    .split("\n")
    .map((row) => {
      if (/^\s*(```|~~~)/.test(row)) {
        fenced = !fenced;
        return row;
      }
      if (fenced) return swap(row, true);
      return row
        .split("`")
        .map((chunk, index) => swap(chunk, index % 2 === 1))
        .join("`");
    })
    .join("\n");
}
