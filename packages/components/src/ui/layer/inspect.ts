import type { Rect } from "./place";

export interface Inspectcontext {
  surface: string;
  groupid?: string | null;
  grouptitle?: string | null;
  sessionid?: string | null;
  agentname?: string | null;
  route: string;
}

export interface Hovertarget {
  selector: string;
  component: string;
  bounds: string;
  rect: Rect;
}

export interface Inspecttarget extends Hovertarget {
  excerpt: string;
  html: string;
  styles: string;
}

export interface Loupeanchor {
  scope: "element";
  "group_id"?: string | null;
  "group_title": string;
  "session_id"?: string | null;
  "agent_name"?: string | null;
  excerpt?: string | null;
  route: string;
  selector: string;
  component: string;
  html: string;
  bounds: string;
  styles: string;
}

const svgtags = new Set(["svg", "path", "circle", "line", "rect", "polyline", "polygon"]);
const roots = new Set(["html", "body"]);
const landmarks = new Set([
  "header",
  "nav",
  "main",
  "aside",
  "section",
  "article",
  "footer",
  "dialog",
  "form",
  "table",
  "button",
  "a",
]);

const clip = (text: string, max: number) => {
  const flat = text.replace(/\s+/g, " ").trim();
  return flat.length <= max ? flat : flat.slice(0, max - 1) + "…";
};

const esc = (text: string) => clip(text, 36).replace(/["\\]/g, "\\$&");

const isowned = (el: Element | null) =>
  Boolean(el?.closest?.("[data-ws-loupe]") || el?.closest?.("[data-ws-pick-list]"));

export function picknode(el: Element | null): Element | null {
  if (!el || isowned(el)) return null;
  if (!svgtags.has((el.tagName ?? "").toLowerCase())) return el;
  const host = el.closest?.("button, a, [role], [data-ws-component], [data-paint]");
  if (host && !isowned(host)) return host;
  let cur = el.parentElement;
  while (cur && svgtags.has((cur.tagName ?? "").toLowerCase())) cur = cur.parentElement;
  return cur && !isowned(cur) ? cur : el;
}

function segment(el: Element): { text: string; stop: boolean } {
  const tag = (el.tagName ?? "div").toLowerCase();
  const id = el.id?.trim();
  if (id && /^[A-Za-z0-9_-]+$/.test(id)) return { text: "#" + id, stop: true };
  for (const attr of Array.from(el.attributes ?? [])) {
    if (attr.name.startsWith("data-ws-") && attr.value.trim()) {
      return { text: `${tag}[${attr.name}="${esc(attr.value)}"]`, stop: false };
    }
  }
  const aria = el.getAttribute?.("aria-label")?.trim();
  if (aria) return { text: `${tag}[aria-label="${esc(aria)}"]`, stop: false };
  const cls = Array.from(el.classList ?? [])
    .filter((name) => name && !/^s-[a-z0-9_-]+$/i.test(name) && !/^svelte-/i.test(name))
    .slice(0, 2);
  return { text: cls.length ? `${tag}.${cls.join(".")}` : tag, stop: false };
}

export function selector(el: Element): string {
  const parts: string[] = [];
  for (let cur: Element | null = el; cur && parts.length < 5; cur = cur.parentElement) {
    const tag = (cur.tagName ?? "").toLowerCase();
    if (!tag || roots.has(tag)) break;
    const part = segment(cur);
    parts.unshift(part.text);
    if (part.stop) break;
  }
  return parts.join(" > ") || (el.tagName ?? "element").toLowerCase();
}

export function component(el: Element): string {
  const chain: string[] = [];
  for (let cur: Element | null = el, leaf = true; cur && chain.length < 4; cur = cur.parentElement, leaf = false) {
    const tag = (cur.tagName ?? "").toLowerCase();
    if (!tag || roots.has(tag)) break;
    const raw =
      cur.getAttribute?.("data-ws-component") ||
      cur.getAttribute?.("aria-label") ||
      cur.getAttribute?.("data-surface") ||
      (leaf && (tag === "button" || tag === "a") ? cur.textContent : "") ||
      (landmarks.has(tag) ? tag : "");
    const name = clip(raw ?? "", 32);
    if (name && chain[0] !== name) chain.unshift(name);
  }
  return chain.join(" › ") || (el.tagName ?? "element").toLowerCase();
}

export function sanitize(el: Element): string {
  let raw = el.outerHTML ?? "";
  if (typeof el.cloneNode === "function") {
    const clone = el.cloneNode(true) as Element;
    const inputs = Array.from(clone.querySelectorAll?.('input[type="password"]') ?? []);
    if ((clone.tagName ?? "").toLowerCase() === "input" && clone.getAttribute?.("type")?.toLowerCase() === "password") {
      inputs.push(clone);
    }
    for (const field of inputs) field.setAttribute("value", "***");
    raw = clone.outerHTML ?? "";
  }
  const masked = raw.replace(/<input\b[^>]*type\s*=\s*["']?password["']?[^>]*>/gi, (tag) =>
    tag.replace(/\bvalue\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)/gi, 'value="***"'),
  );
  return clip(masked, 360);
}

export function styles(el: Element): string {
  if (typeof globalThis.getComputedStyle !== "function") return "";
  const cs = globalThis.getComputedStyle(el);
  return (
    [
      ["display", cs.display],
      ["position", cs.position],
      ["font-size", cs.fontSize],
      ["color", cs.color],
      ["background", cs.backgroundColor],
    ] as const
  )
    .filter(([, val]) => Boolean(val))
    .map(([key, val]) => `${key}:${val}`)
    .join("; ");
}

function measure(node: Element): { rect: Rect; bounds: string } {
  const r = node.getBoundingClientRect?.() ?? { left: 0, right: 0, top: 0, bottom: 0, width: 0, height: 0 };
  const rect: Rect = { left: r.left, right: r.right, top: r.top, bottom: r.bottom, width: r.width, height: r.height };
  return {
    rect,
    bounds: `${Math.round(rect.width)}x${Math.round(rect.height)} @ (${Math.round(rect.left)},${Math.round(rect.top)})`,
  };
}

export function hover(el: Element | null): Hovertarget | null {
  const node = picknode(el);
  if (!node) return null;
  const { rect, bounds } = measure(node);
  return {
    selector: selector(node),
    component: component(node),
    bounds,
    rect,
  };
}

export function inspect(el: Element | null): Inspecttarget | null {
  const node = picknode(el);
  if (!node) return null;
  const { rect, bounds } = measure(node);
  return {
    selector: selector(node),
    component: component(node),
    excerpt: clip(node.textContent ?? "", 160),
    html: sanitize(node),
    bounds,
    styles: styles(node),
    rect,
  };
}

export function buildanchor(ctx: Inspectcontext, target: Inspecttarget): Loupeanchor {
  return {
    scope: "element",
    group_id: ctx.groupid ?? null,
    group_title: ctx.grouptitle?.trim() || "Global Workbench",
    session_id: ctx.sessionid ?? null,
    agent_name: ctx.agentname ?? null,
    excerpt: target.excerpt || null,
    route: ctx.route || "#/",
    selector: target.selector,
    component: target.component,
    html: target.html,
    bounds: target.bounds,
    styles: target.styles,
  };
}
