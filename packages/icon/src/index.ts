export type Iconnode =
  | { type: "path"; d: string }
  | { type: "circle"; cx: number; cy: number; r: number }
  | { type: "rect"; x: number; y: number; width: number; height: number; rx?: number }
  | { type: "line"; x1: number; y1: number; x2: number; y2: number }
  | { type: "polyline"; points: string }
  | { type: "polygon"; points: string };

const path = (d: string): Iconnode => ({ type: "path", d });
const circle = (cx: number, cy: number, r: number): Iconnode => ({ type: "circle", cx, cy, r });
const rect = (x: number, y: number, width: number, height: number, rx?: number): Iconnode => ({
  type: "rect",
  x,
  y,
  width,
  height,
  rx,
});
const line = (x1: number, y1: number, x2: number, y2: number): Iconnode => ({ type: "line", x1, y1, x2, y2 });
const polyline = (points: string): Iconnode => ({ type: "polyline", points });
const polygon = (points: string): Iconnode => ({ type: "polygon", points });

const sparkle: readonly Iconnode[] = [
  path("M8 1.5C8 5.2 10.8 8 14.5 8C10.8 8 8 10.8 8 14.5C8 10.8 5.2 8 1.5 8C5.2 8 8 5.2 8 1.5Z"),
];
const wing: readonly Iconnode[] = [path("M2.2 6.8L13.8 2.5L9.8 13.8L7.4 9.2L2.2 6.8Z"), line(7.4, 9.2, 13.8, 2.5)];
const checkmark: readonly Iconnode[] = [polyline("2.8,8.4 6.2,11.8 13.2,4.4")];

const source = {
  folder: [
    path(
      "M1.8 4.5V3.5C1.8 2.9 2.2 2.5 2.8 2.5H6.2L7.8 4.5H13.2C13.8 4.5 14.2 4.9 14.2 5.5V12.5C14.2 13.1 13.8 13.5 13.2 13.5H2.8C2.2 13.5 1.8 13.1 1.8 12.5Z",
    ),
  ],
  clock: [circle(8, 8, 6.2), polyline("8,4.6 8,8 10.6,9.8")],
  heartbeat: [polyline("1.5,8 4.2,8 6,3.2 9.4,12.8 11.4,8 14.5,8")],
  pause: [circle(8, 8, 6.2), line(6.2, 5.5, 6.2, 10.5), line(9.8, 5.5, 9.8, 10.5)],
  off: [circle(8, 8, 5.8), line(3.8, 12.2, 12.2, 3.8)],
  alert: [path("M8 1.6L14.6 13.6H1.4ZM7.3 5.5H8.7V9.4H7.3ZM7.3 10.8H8.7V12.2H7.3Z")],
  archive: [
    rect(1.8, 2.2, 12.4, 3, 0.8),
    path("M3.2 5.2V13.2C3.2 13.5 3.5 13.8 3.8 13.8H12.2C12.5 13.8 12.8 13.5 12.8 13.2V5.2"),
    line(6.2, 8.5, 9.8, 8.5),
  ],
  sliders: [
    line(2, 5, 5, 5),
    line(8, 5, 14, 5),
    rect(5, 3.2, 3, 3.6, 0.8),
    line(2, 11, 8.5, 11),
    line(11.5, 11, 14, 11),
    rect(8.5, 9.2, 3, 3.6, 0.8),
  ],
  dot: [circle(8, 8, 2.4)],
  search: [circle(7, 7, 4.8), line(10.6, 10.6, 14.2, 14.2)],
  formation: [
    rect(6, 1.8, 4, 3.4, 0.8),
    rect(1.8, 10.8, 4, 3.4, 0.8),
    rect(10.2, 10.8, 4, 3.4, 0.8),
    line(8, 5.2, 8, 8),
    path("M3.8 10.8V8H12.2V10.8"),
  ],
  seat: [
    path("M4 8.5V3C4 2.4 4.4 2 5 2H11C11.6 2 12 2.4 12 3V8.5"),
    path("M2.2 7.5V11.8H13.8V7.5"),
    line(4.2, 11.8, 4.2, 14.2),
    line(11.8, 11.8, 11.8, 14.2),
    line(2.2, 9.2, 13.8, 9.2),
  ],
  codex: [path("M5.5 4.5L2 8L5.5 11.5"), path("M10.5 4.5L14 8L10.5 11.5"), line(9.2, 3.5, 6.8, 12.5)],
  gemini: sparkle,
  agy: sparkle,
  pi: [
    path("M2.5 5.2C4.5 4.2 11.5 4.2 13.5 4.6"),
    path("M5.8 4.8L4.8 13"),
    path("M10.4 4.6V11.3C10.4 12.5 11.2 13.2 12.4 13C12.9 12.9 13.3 12.6 13.6 12.2"),
  ],
  feishu: wing,
  channel: wing,
  play: [polygon("4.5,2.6 13.6,8 4.5,13.4")],
  stop: [rect(3.2, 3.2, 9.6, 9.6, 1.5)],
  steer: [path("M3 13.5V8.2C3 5.4 5.2 3.2 8 3.2H13.5"), polyline("10.5,1.5 13.5,3.2 11,5.8")],
  check: checkmark,
  feedback: [
    path(
      "M2.6 3.2H13.4A1.2 1.2 0 0 1 14.6 4.4V10.4A1.2 1.2 0 0 1 13.4 11.6H7L3.4 14.2V11.6H2.6A1.2 1.2 0 0 1 1.4 10.4V4.4A1.2 1.2 0 0 1 2.6 3.2Z",
    ),
    line(4.8, 6.2, 11.2, 6.2),
    line(4.8, 8.6, 8.8, 8.6),
  ],
  copy: [
    rect(5.4, 5.4, 8.2, 8.2, 1.4),
    path("M3.4 10.6H3A1.2 1.2 0 0 1 1.8 9.4V3.4A1.2 1.2 0 0 1 3 2.2H9A1.2 1.2 0 0 1 10.2 3.4V3.8"),
  ],
  confirm: checkmark,
  warn: [polygon("8,1.8 14.4,13.6 1.6,13.6"), line(8, 6, 8, 9), circle(8, 11.3, 0.45)],
  lock: [
    rect(3, 7, 10, 6.8, 1.4),
    path("M5.2 7V4.6C5.2 3 6.4 1.8 8 1.8C9.6 1.8 10.8 3 10.8 4.6V7"),
    line(8, 9.8, 8, 11.2),
  ],
  shield: [path("M8 1.6L13.6 3.6V7.4C13.6 10.9 11.2 13.4 8 14.5C4.8 13.4 2.4 10.9 2.4 7.4V3.6Z")],
  branch: [
    circle(4, 3.5, 1.5),
    circle(4, 12.5, 1.5),
    circle(12, 4.5, 1.5),
    line(4, 5, 4, 11),
    path("M12 6C12 9 9.5 9.5 4 9.5"),
  ],
  trash: [
    line(2.2, 4.2, 13.8, 4.2),
    path("M5.8 4.2V2.6C5.8 2.2 6.1 1.9 6.5 1.9H9.5C9.9 1.9 10.2 2.2 10.2 2.6V4.2"),
    path("M3.8 4.2L4.4 13.2C4.4 13.6 4.8 14 5.2 14H10.8C11.2 14 11.6 13.6 11.6 13.2L12.2 4.2"),
    line(6.6, 7, 6.6, 11),
    line(9.4, 7, 9.4, 11),
  ],
  board: [rect(2, 2.4, 12, 11.2, 1.6), line(2, 6, 14, 6), line(6.4, 6, 6.4, 13.6)],
  file: [
    path("M3.2 1.8H9.2L12.8 5.4V14.2H3.2Z"),
    polyline("9.2,1.8 9.2,5.4 12.8,5.4"),
    line(5.6, 8.8, 10.4, 8.8),
    line(5.6, 11.5, 9, 11.5),
  ],
  sun: [
    circle(8, 8, 2.8),
    line(8, 1.6, 8, 3),
    line(8, 13, 8, 14.4),
    line(1.6, 8, 3, 8),
    line(13, 8, 14.4, 8),
    line(3.5, 3.5, 4.5, 4.5),
    line(11.5, 11.5, 12.5, 12.5),
    line(3.5, 12.5, 4.5, 11.5),
    line(11.5, 4.5, 12.5, 3.5),
  ],
  moon: [path("M12.6 9.8A5.4 5.4 0 0 1 6.2 3.4A5.6 5.6 0 1 0 12.6 9.8Z")],
  plus: [line(8, 2.6, 8, 13.4), line(2.6, 8, 13.4, 8)],
  close: [line(3.4, 3.4, 12.6, 12.6), line(3.4, 12.6, 12.6, 3.4)],
  refresh: [polyline("13.8,2.6 13.8,6.2 10.2,6.2"), path("M13.5 6.2A5.8 5.8 0 1 0 13.6 10.2")],
  terminal: [polyline("2.5,4.2 6.4,8 2.5,11.8"), line(8.2, 11.8, 13.8, 11.8)],
  send: [path("M1.8 2.4L14.4 8L1.8 13.6L4.2 8Z"), line(4.2, 8, 14.4, 8)],
  panel: [rect(2, 2.2, 12, 11.6, 1.5), line(10, 2.2, 10, 13.8)],
  back: [polyline("10.2,3.2 5.4,8 10.2,12.8")],
  chevron: [polyline("6,3.5 10.5,8 6,12.5")],
  clip: [
    path(
      "M11 4.2V10.4C11 12.4 9.4 14 7.4 14C5.4 14 3.8 12.4 3.8 10.4V4.6C3.8 3.2 4.9 2 6.3 2C7.7 2 8.8 3.2 8.8 4.6V10C8.8 10.8 8.2 11.4 7.4 11.4C6.6 11.4 6 10.8 6 10V5.2",
    ),
  ],
  grip: [
    circle(5.5, 4, 0.7),
    circle(10.5, 4, 0.7),
    circle(5.5, 8, 0.7),
    circle(10.5, 8, 0.7),
    circle(5.5, 12, 0.7),
    circle(10.5, 12, 0.7),
  ],
  operator: [circle(8, 5, 2.6), path("M2.8 13.8C3.4 11 5.4 9.6 8 9.6C10.6 9.6 12.6 11 13.2 13.8")],
  leader: [path("M2.4 11.8L3.4 5.2L6.4 8.2L8 3.6L9.6 8.2L12.6 5.2L13.6 11.8Z"), line(3, 14, 13, 14)],
  secretary: [
    rect(3.2, 2.4, 9.6, 11.6, 1.5),
    path("M6 2.4V4.2H10V2.4"),
    line(5.8, 7.6, 10.2, 7.6),
    line(5.8, 10.6, 9, 10.6),
  ],
  deputy: [
    path("M8 1.6L13.4 3.8V7.6C13.4 10.9 11.1 13.3 8 14.4C4.9 13.3 2.6 10.9 2.6 7.6V3.8Z"),
    polyline("5.6,7.4 8,5.4 10.4,7.4"),
    polyline("5.6,10.2 8,8.2 10.4,10.2"),
  ],
  worker: [rect(2.4, 4.8, 11.2, 8.6, 2), line(8, 2, 8, 4.8), circle(6, 9.1, 0.7), circle(10, 9.1, 0.7)],
  system: [
    circle(8, 8, 2.4),
    line(8, 1.8, 8, 3.6),
    line(8, 12.4, 8, 14.2),
    line(1.8, 8, 3.6, 8),
    line(12.4, 8, 14.2, 8),
    line(3.6, 3.6, 4.9, 4.9),
    line(11.1, 11.1, 12.4, 12.4),
    line(12.4, 3.6, 11.1, 4.9),
    line(4.9, 11.1, 3.6, 12.4),
  ],
  task: [rect(2.4, 2.4, 11.2, 11.2, 2), polyline("5.4,8.2 7.2,10 10.8,6.2")],
  timer: [circle(8, 9.2, 4.8), line(8, 6.8, 8, 9.2), line(8, 9.2, 10, 10.4), line(6.2, 2, 9.8, 2), line(8, 2, 8, 4.4)],
  decision: [polygon("8,1.8 14.2,8 8,14.2 1.8,8"), line(8, 5.2, 8, 8.4), circle(8, 10.8, 0.45)],
  running: [circle(8, 8, 6), polygon("6.8,5.6 11,8 6.8,10.4")],
  idle: [circle(8, 8, 6), line(6.4, 5.8, 6.4, 10.2), line(9.6, 5.8, 9.6, 10.2)],
  quota: [path("M2.6 11.6A6 6 0 1 1 13.4 11.6"), line(8, 9.6, 11, 6.6), circle(8, 9.6, 0.9)],
  list: [
    circle(3.2, 4.4, 0.6),
    line(6.2, 4.4, 13.6, 4.4),
    circle(3.2, 8, 0.6),
    line(6.2, 8, 13.6, 8),
    circle(3.2, 11.6, 0.6),
    line(6.2, 11.6, 13.6, 11.6),
  ],
  anchor: [circle(8, 3.6, 1.6), line(8, 5.2, 8, 14), line(5.2, 7.6, 10.8, 7.6), path("M3 9.6A5 5 0 0 0 13 9.6")],
  hourglass: [
    line(3.5, 2, 12.5, 2),
    line(3.5, 14, 12.5, 14),
    path("M4.6 2V4.6L8 8L11.4 4.6V2"),
    path("M4.6 14V11.4L8 8L11.4 11.4V14"),
  ],
  feather: [
    path("M13.5 2.5C10.5 2.5 7 4.4 5.2 7.4L3.8 10.6L5.4 12.2L8.6 10.8C11.6 9 13.5 5.5 13.5 2.5Z"),
    line(2.2, 13.8, 10.4, 5.6),
  ],
  radar: [circle(8, 8, 6), circle(8, 8, 3.2), circle(8, 8, 0.7), line(8, 8, 12.4, 3.6)],
  compass: [circle(8, 8, 6.2), polygon("10.8,5.2 9.2,9.2 5.2,10.8 6.8,6.8")],
  database: [
    path("M2.8 4.2A5.2 2 0 1 0 13.2 4.2A5.2 2 0 1 0 2.8 4.2Z"),
    path("M2.8 8A5.2 2 0 0 0 13.2 8"),
    path("M2.8 4.2V11.8A5.2 2 0 0 0 13.2 11.8V4.2"),
  ],
  server: [
    rect(2, 2.4, 12, 4.6, 1.2),
    rect(2, 9, 12, 4.6, 1.2),
    circle(4.6, 4.7, 0.55),
    circle(4.6, 11.3, 0.55),
    line(8.2, 4.7, 11.6, 4.7),
    line(8.2, 11.3, 11.6, 11.3),
  ],
  anvil: [
    path("M5 4.6H13.8V7.4C13.8 8.6 12.8 9.4 11.4 9.4H5.8C4.8 9.4 3.4 8.2 2 6.2L5 4.6Z"),
    path("M6.4 9.4L5.2 12.8H12.2L11 9.4"),
    line(3.8, 13.4, 13.6, 13.4),
  ],
} as const;

export const signs = Object.freeze(source);
export const icons = signs;
export const title = "Workshop";
export type Sign = keyof typeof source;

const exact: Record<string, Sign> = {
  resident: "anchor",
  ephemeral: "hourglass",
  "core-business": "shield",
  "routing:light-canary": "feather",
  "inspect:auto": "radar",
  leader: "leader",
  "system:leader": "leader",
  worker: "worker",
  "system:worker": "worker",
  secretary: "secretary",
  scout: "feather",
  "secretary:deputy": "deputy",
  "secretary:patrol": "heartbeat",
  "secretary:feedback-triage": "feedback",
  "domain:platform": "anvil",
  "domain:warehouse": "database",
  "domain:infra": "server",
  "domain:delivery": "compass",
  "domain:od": "compass",
  "domain:od-cloud": "compass",
  "domain:efficiency": "timer",
  inspector: "radar",
  patrol: "heartbeat",
  hygiene: "heartbeat",
  "cli-audit": "terminal",
};

export function tagsign(tag: string): Sign | null {
  const key = tag.trim().toLowerCase();
  if (!key) return null;
  if (key in exact) return exact[key];
  if (key.endsWith(":patrol") || key.endsWith(":hygiene")) return "heartbeat";
  if (key.startsWith("domain:od")) return "compass";
  if (key.startsWith("secretary:")) return "secretary";
  return null;
}

export { path, circle, rect, line, polyline, polygon };
