export type Hit = {
  line: number;
  depth: number;
};

export function indent(text: string, unit: number, limit: number): Hit | undefined {
  const rows = text.split("\n");
  for (let index = 0; index < rows.length; index++) {
    const row = rows[index] ?? "";
    if (!row.trim()) continue;
    const depth = Math.ceil(leading(row, unit) / unit);
    if (depth > limit) return { line: index + 1, depth };
  }
  return undefined;
}

function leading(row: string, unit: number): number {
  let width = 0;
  for (const char of row) {
    if (char === " ") width += 1;
    else if (char === "\t") width += unit;
    else break;
  }
  return width;
}
