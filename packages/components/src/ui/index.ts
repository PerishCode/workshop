export { default as Shell } from "./document/Shell.svelte";
export { default as Frame } from "./document/Frame.svelte";
export { default as Splash } from "./document/Splash.svelte";
export { default as Grid } from "./arrange/Grid.svelte";
export { default as Line } from "./arrange/Line.svelte";
export { default as Stack } from "./arrange/Stack.svelte";
export { default as Split } from "./arrange/Split.svelte";
export { default as Card } from "./enclose/Card.svelte";
export { default as Form } from "./enclose/Form.svelte";
export { default as Console } from "./enclose/Console.svelte";
export { default as Pane } from "./enclose/Pane.svelte";
export { default as Band } from "./enclose/Band.svelte";
export { default as Row } from "./enclose/Row.svelte";
export { default as Thread } from "./enclose/Thread.svelte";
export { default as Bubble } from "./enclose/Bubble.svelte";
export { default as Alert } from "./enclose/Alert.svelte";
export type { Bubblechip } from "./enclose/Bubble.svelte";
export { default as Text } from "./mark/Text.svelte";
export { default as Note } from "./mark/Note.svelte";
export { default as Tag } from "./mark/Tag.svelte";
export { default as Meter } from "./mark/Meter.svelte";
export { default as Icon } from "./mark/Icon.svelte";
export { default as Brand } from "./mark/Brand.svelte";
export { default as Empty } from "./mark/Empty.svelte";
export { default as Rule } from "./mark/Rule.svelte";
export { default as Prose } from "./mark/Prose.svelte";
export { default as Fold } from "./mark/Fold.svelte";
export { default as Button } from "./focus/Button.svelte";
export { default as Field } from "./focus/Field.svelte";
export { default as Search } from "./focus/Search.svelte";
export { default as Pick } from "./focus/Pick.svelte";
export { default as Segment } from "./focus/Segment.svelte";
export { default as Tree } from "./focus/Tree.svelte";
export type { Treenode } from "./focus/Tree.svelte";
export { default as Nav } from "./focus/Nav.svelte";
export type { Navitem } from "./focus/Nav.svelte";
export { default as Composer } from "./focus/Composer.svelte";
export { default as Brief } from "./focus/Brief.svelte";
export type { Attachment, Provenance } from "./focus/Brief.svelte";
export { default as Interact } from "./focus/Interact.svelte";
export { default as Modal } from "./layer/Modal.svelte";
export { default as Toast } from "./layer/Toast.svelte";
export { default as Menu } from "./layer/Menu.svelte";
export { default as Dock } from "./layer/Dock.svelte";
export { default as Loupe } from "./layer/Loupe.svelte";
export type { Inspectcontext, Inspecttarget } from "./layer/inspect";
export type { Menuitem } from "./layer/Menu.svelte";

const rooms = {
  Shell: "document",
  Frame: "document",
  Splash: "document",
  Grid: "arrange",
  Line: "arrange",
  Stack: "arrange",
  Split: "arrange",
  Card: "enclose",
  Form: "enclose",
  Console: "enclose",
  Pane: "enclose",
  Band: "enclose",
  Row: "enclose",
  Thread: "enclose",
  Bubble: "enclose",
  Alert: "enclose",
  Text: "mark",
  Note: "mark",
  Tag: "mark",
  Meter: "mark",
  Icon: "mark",
  Brand: "mark",
  Empty: "mark",
  Rule: "mark",
  Prose: "mark",
  Fold: "mark",
  Button: "focus",
  Field: "focus",
  Search: "focus",
  Pick: "focus",
  Segment: "focus",
  Tree: "focus",
  Nav: "focus",
  Composer: "focus",
  Brief: "focus",
  Interact: "focus",
  Modal: "layer",
  Toast: "layer",
  Menu: "layer",
  Dock: "layer",
  Loupe: "layer",
} as const;

export { rooms as ROOMS };
