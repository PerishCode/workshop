export type Branch = {
  id: string;
  expanded?: boolean;
  children?: readonly Branch[];
};

export type Entry<T extends Branch = Branch> = {
  id: string;
  node: T;
  parent?: string;
  open: boolean;
};

export function flatten<T extends Branch>(
  items: readonly T[],
  overrides: Record<string, boolean>,
  parent?: string,
): Entry<T>[] {
  const out: Entry<T>[] = [];
  for (const node of items) {
    const open = overrides[node.id] ?? node.expanded ?? false;
    out.push({ id: node.id, node, parent, open });
    if (node.children?.length && open) {
      out.push(...flatten(node.children as readonly T[], overrides, node.id));
    }
  }
  return out;
}

export type Step = { kind: "focus"; id: string } | { kind: "toggle"; id: string; open: boolean };

export function step<T extends Branch>(entries: readonly Entry<T>[], id: string, key: string): Step | undefined {
  const index = entries.findIndex((entry) => entry.id === id);
  if (index < 0) return undefined;
  const current = entries[index];
  if (key === "ArrowDown") return index + 1 < entries.length ? { kind: "focus", id: entries[index + 1].id } : undefined;
  if (key === "ArrowUp") return index > 0 ? { kind: "focus", id: entries[index - 1].id } : undefined;
  if (key === "Home") return entries[0] ? { kind: "focus", id: entries[0].id } : undefined;
  if (key === "End") return entries.at(-1) ? { kind: "focus", id: entries.at(-1)!.id } : undefined;
  if (key === "ArrowRight") {
    if (!current.node.children?.length) return undefined;
    if (!current.open) return { kind: "toggle", id: current.id, open: true };
    return index + 1 < entries.length ? { kind: "focus", id: entries[index + 1].id } : undefined;
  }
  if (key === "ArrowLeft") {
    if (current.node.children?.length && current.open) return { kind: "toggle", id: current.id, open: false };
    if (current.parent) return { kind: "focus", id: current.parent };
  }
  return undefined;
}

export function reorder(ids: readonly string[], from: string, target: string, after: boolean): string[] | undefined {
  if (!from || !target || from === target) return undefined;
  const source = ids.indexOf(from);
  if (source < 0 || !ids.includes(target)) return undefined;
  const rest = ids.filter((id) => id !== from);
  const index = rest.indexOf(target);
  if (index < 0) return undefined;
  const at = after ? index + 1 : index;
  const next = [...rest.slice(0, at), from, ...rest.slice(at)];
  if (next.every((id, pos) => id === ids[pos])) return undefined;
  return next;
}
