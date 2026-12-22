export const measure = "84rem";

export type Bay = "grid" | "line" | "stack" | "split";
export type Skin = "ground" | "panel" | "surface" | "deck";

export function bay(layout: Bay) {
  return { "data-bay": layout };
}

export function skin(surface: Skin) {
  return { "data-skin": surface };
}

export { bay as Bay, skin as Skin };
