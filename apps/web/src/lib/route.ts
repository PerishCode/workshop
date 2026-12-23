import type { Dashtab } from "@workshop/client";

export interface Route {
  surface: string;
  group: string;
  agent: string;
  tab?: Dashtab;
  material?: string;
}

export type Desk = "group" | "project" | "board" | "agent";

export interface Navstate {
  surface: string;
  lastdesk: Desk;
  scope: string;
  tab?: Dashtab;
}

export function navnext(state: Navstate, target: string): Navstate & { refresh: boolean } {
  if (target === "dashboard") {
    return { ...state, surface: "dashboard", scope: "", refresh: state.scope !== "" };
  }
  return { ...state, surface: target === "workspace" ? state.lastdesk : target, refresh: false };
}

export function jumptelemetry(state: Navstate, groupid: string): Navstate {
  return { ...state, surface: "dashboard", tab: "telemetry", scope: groupid };
}

const surfaces = new Set(["dashboard", "channels", "harnesses", "templates"]);
const dashtabs = new Set<Dashtab>(["overview", "telemetry", "operations", "governance"]);

function decode(part: string) {
  try {
    return decodeURIComponent(part);
  } catch {
    return part;
  }
}

export function parsehash(raw = ""): Route {
  const parts = raw.replace(/^#/, "").replace(/^\/+/, "").split("/").filter(Boolean);
  if (parts[0] === "dashboard" && parts.length === 2 && dashtabs.has(parts[1] as Dashtab)) {
    return { surface: "dashboard", tab: parts[1] as Dashtab, group: "", agent: "" };
  }
  if (parts.length === 1 && surfaces.has(parts[0])) {
    return { surface: parts[0], group: "", agent: "" };
  }
  if (parts[0] === "groups" && parts[1]) {
    const group = decode(parts[1]);
    if (parts[2] === "project") {
      return { surface: "project", group, agent: "" };
    }
    if (parts[2] === "board") {
      return { surface: "board", group, agent: "" };
    }
    if (parts[2] === "agents" && parts[3]) {
      return { surface: "agent", group, agent: decode(parts[3]) };
    }
    if (parts[2] === "materials" && parts[3]) {
      return { surface: "group", group, agent: "", material: decode(parts[3]) };
    }
    return { surface: "group", group, agent: "" };
  }
  return { surface: "group", group: "", agent: "" };
}

export function formathash(route: Route) {
  if (route.surface === "dashboard") {
    if (route.tab && route.tab !== "overview" && dashtabs.has(route.tab)) {
      return "#/dashboard/" + route.tab;
    }
    return "#/dashboard";
  }
  if (surfaces.has(route.surface)) return "#/" + route.surface;
  if (route.surface === "agent" && route.group && route.agent) {
    return "#/groups/" + encodeURIComponent(route.group) + "/agents/" + encodeURIComponent(route.agent);
  }
  if (route.surface === "project" && route.group) {
    return "#/groups/" + encodeURIComponent(route.group) + "/project";
  }
  if (route.surface === "board" && route.group) {
    return "#/groups/" + encodeURIComponent(route.group) + "/board";
  }
  if (route.group && route.material) {
    return "#/groups/" + encodeURIComponent(route.group) + "/materials/" + encodeURIComponent(route.material);
  }
  if (route.group) return "#/groups/" + encodeURIComponent(route.group);
  return "";
}
