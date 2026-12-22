<script lang="ts">
import type { Feedbackanchor, Theme } from "@workshop/client";
import {
  Line,
  Brand,
  Text,
  Tag,
  Nav,
  Button,
  Menu,
  Loupe,
  title,
  telemetryscope,
  type Inspectcontext,
  type Navitem,
  type Sign,
  type Tone,
} from "@workshop/components";
import { nexttheme, themeicon, themelabel } from "../../window/theme";

let {
  status,
  busy,
  surface = "group",
  navigate,
  refresh,
  check,
  hints,
  theme,
  tone = $bindable("dark"),
  ontheme,
  inspectctx,
  feedbacktargets,
  onfeedback,
}: {
  status: string;
  busy: boolean;
  surface?: string;
  navigate: (next: string) => void;
  refresh: () => void;
  check?: () => void;
  hints?: () => void;
  theme?: Theme;
  tone?: Tone;
  ontheme?: (next: Theme) => void;
  inspectctx?: Inspectcontext;
  feedbacktargets?: Array<{
    id: string;
    label: string;
    icon?: Sign;
    badge?: string;
    description?: string;
    default?: boolean;
  }>;
  onfeedback?: (anchor: Feedbackanchor, comment: string, targetid?: string) => void | boolean | Promise<void | boolean>;
} = $props();

const links: Navitem[] = [
  { id: "workspace", label: "Workspace", icon: "board" },
  { id: "dashboard", label: "Dashboard", icon: "sliders" },
  { id: "channels", label: "Channels", icon: "channel" },
];

telemetryscope({ surface: "header" });

let mode = $derived<Theme>(theme ?? tone);
let upcoming = $derived(nexttheme(mode));
let active = $derived(
  surface === "group" || surface === "project" || surface === "board" || surface === "agent" ? "workspace" : surface,
);
let loupectx = $derived<Inspectcontext>(inspectctx ?? { surface, route: "#/" });

function picktheme(next: Theme) {
  if (ontheme) ontheme(next);
  else tone = next === "system" ? (tone === "dark" ? "light" : "dark") : next;
}

let items = $derived([
  {
    label: "Harnesses",
    icon: "terminal" as const,
    selected: surface === "harnesses",
    onclick: () => navigate("harnesses"),
  },
  {
    label: "Templates",
    icon: "file" as const,
    selected: surface === "templates",
    onclick: () => navigate("templates"),
  },
  { label: busy ? "Refreshing…" : "Refresh", icon: "refresh" as const, onclick: refresh },
  ...(hints ? [{ label: "Idle Hints", icon: "clock" as const, onclick: hints }] : []),
  ...(check ? [{ label: "Check upgrade", onclick: check }] : []),
  {
    id: "theme-dark",
    label: "Theme: Dark",
    icon: "moon" as const,
    selected: mode === "dark",
    onclick: () => picktheme("dark"),
  },
  {
    id: "theme-light",
    label: "Theme: Light",
    icon: "sun" as const,
    selected: mode === "light",
    onclick: () => picktheme("light"),
  },
  {
    id: "theme-system",
    label: "Theme: System",
    icon: "system" as const,
    selected: mode === "system",
    onclick: () => picktheme("system"),
  },
]);
</script>

<Line>
  <Brand size={22} />
  <Text kind="heading" as="h1">{title}</Text>
  <Tag tone={status === "Live" ? "ok" : "warn"} dot pulse={status === "Live"}>{status}</Tag>
</Line>
<Nav label="Control Plane" items={links} {active} onselect={navigate} />
<Line>
  <Loupe context={loupectx} targets={feedbacktargets} onsend={onfeedback} />
  <Button
    label={themelabel(upcoming)}
    aria={`Theme: ${themelabel(mode)}. Switch to ${themelabel(upcoming)}`}
    track={`theme-${upcoming}`}
    icon={themeicon(upcoming)}
    size="sm"
    kind="ghost"
    onclick={() => picktheme(upcoming)}
  />
  <Menu label="Settings" icon="sliders" size="sm" kind="ghost" align="end" {items} />
</Line>
