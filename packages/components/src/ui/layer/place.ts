export type Rect = {
  left: number;
  right: number;
  top: number;
  bottom: number;
  width: number;
  height: number;
};

export type Size = {
  width: number;
  height: number;
};

export type Box = {
  left: number;
  top: number;
};

export function place(
  trigger: Rect,
  menu: Size,
  viewport: Size,
  align: "start" | "end" = "start",
  prefer: "down" | "up" = "down",
  gap = 4,
  margin = 8,
): Box {
  const below = viewport.height - trigger.bottom - gap - margin;
  const above = trigger.top - gap - margin;
  const up = prefer === "up" ? !(above < menu.height && below > above) : below < menu.height && above > below;
  const rawtop = up ? trigger.top - gap - menu.height : trigger.bottom + gap;
  const maxtop = Math.max(margin, viewport.height - menu.height - margin);
  const top = Math.min(Math.max(margin, rawtop), maxtop);
  const startleft = trigger.left;
  const endleft = trigger.right - menu.width;
  const flipend = startleft + menu.width > viewport.width - margin && endleft >= margin;
  const flipstart = endleft < margin && startleft + menu.width <= viewport.width - margin;
  const rawleft = align === "end" ? (flipstart ? startleft : endleft) : flipend ? endleft : startleft;
  const maxleft = Math.max(margin, viewport.width - menu.width - margin);
  const left = Math.min(Math.max(margin, rawleft), maxleft);
  return { left, top };
}
