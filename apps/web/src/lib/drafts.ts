export interface Groupdraft {
  body: string;
  link: string;
  wake: boolean;
}

export interface Drafts {
  group: Record<string, Groupdraft>;
  agent: Record<string, string>;
}

const key = "workshop:drafts";

export function emptydrafts(): Drafts {
  return { group: {}, agent: {} };
}

export function groupdraft(drafts: Drafts, id: string): Groupdraft {
  return drafts.group[id] ?? { body: "", link: "", wake: true };
}

export function loaddrafts(): Drafts {
  try {
    const raw = globalThis.sessionStorage?.getItem(key);
    if (!raw) return emptydrafts();
    const parsed = JSON.parse(raw) as Partial<Drafts>;
    return {
      group: parsed.group && typeof parsed.group === "object" ? parsed.group : {},
      agent: parsed.agent && typeof parsed.agent === "object" ? parsed.agent : {},
    };
  } catch {
    return emptydrafts();
  }
}

export function savedrafts(drafts: Drafts) {
  try {
    globalThis.sessionStorage?.setItem(key, JSON.stringify(drafts));
  } catch {
    return;
  }
}
