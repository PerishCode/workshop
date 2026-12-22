import { readFileSync } from "node:fs";
import { ModuleKind, ScriptTarget, transpileModule } from "typescript";
import { expect, it } from "vitest";
import { continuation, indent, item, unlist } from "@/prose/list";

type Edit = { value: string; cursor: number };

type Press = {
  key: string;
  shift?: boolean;
  meta?: boolean;
  ctrl?: boolean;
  alt?: boolean;
  composing?: boolean;
  code?: number;
  start?: number;
  end?: number;
  disabled?: boolean;
  ime?: boolean;
};

function handler() {
  const source = readFileSync("src/ui/focus/Composer.svelte", "utf8");
  const from = source.indexOf("function keydown(");
  const to = source.indexOf("\n</script>");
  const body = transpileModule(source.slice(from, to), {
    compilerOptions: { target: ScriptTarget.ES2022, module: ModuleKind.ESNext },
  }).outputText;
  return (value: string, press: Press) => {
    let prevented = false;
    let applied: Edit | undefined;
    let sent = false;
    const area = {
      selectionStart: press.start ?? value.length,
      selectionEnd: press.end ?? press.start ?? value.length,
    };
    const event = {
      key: press.key,
      shiftKey: press.shift ?? false,
      metaKey: press.meta ?? false,
      ctrlKey: press.ctrl ?? false,
      altKey: press.alt ?? false,
      isComposing: press.composing ?? false,
      keyCode: press.code ?? 0,
      preventDefault: () => {
        prevented = true;
      },
    };
    const run = new Function(
      "disabled",
      "composing",
      "area",
      "value",
      "continuation",
      "indent",
      "unlist",
      "edit",
      "send",
      `${body}\nreturn keydown;`,
    )(
      press.disabled ?? false,
      press.ime ?? false,
      area,
      value,
      continuation,
      indent,
      unlist,
      (result: Edit | undefined) => {
        applied = result;
        return Boolean(result);
      },
      () => {
        sent = true;
      },
    ) as (target: Record<string, unknown>) => void;
    run(event);
    return { prevented, applied, sent };
  };
}

const dispatch = handler();

it("continues ordered and unordered items", () => {
  expect(continuation("1. one", 6)).toEqual({ value: "1. one\n2. ", cursor: 10 });
  expect(continuation("  - one", 7)).toEqual({ value: "  - one\n  - ", cursor: 12 });
});

it("exits empty items", () => {
  expect(continuation("1. \n2. ", 7)?.value).toBe("1. \n");
});

it("changes list depth", () => {
  expect(indent("- one", 5)?.value).toBe("  - one");
  expect(indent("  - one", 7, true)?.value).toBe("- one");
});

it("parses markers", () => {
  expect(item("  4. text")?.number).toBe(4);
});

it("leaves backspace unintercepted on non-empty list items", () => {
  expect(unlist("1. hello", 8)).toBeUndefined();
  expect(unlist("- hello", 7)).toBeUndefined();
  expect(unlist("* hello", 7)).toBeUndefined();
  expect(unlist("1. hello", 6)).toBeUndefined();
  expect(dispatch("1. hello", { key: "Backspace", start: 8 })).toEqual({
    prevented: false,
    applied: undefined,
    sent: false,
  });
  expect(dispatch("- hello", { key: "Backspace", start: 7 })).toEqual({
    prevented: false,
    applied: undefined,
    sent: false,
  });
});

it("leaves backspace unintercepted at start of list lines", () => {
  expect(unlist("1. hello", 0)).toBeUndefined();
  expect(unlist("- hello", 0)).toBeUndefined();
  expect(unlist("1. hello\n2. world", 9)).toBeUndefined();
  expect(dispatch("1. hello", { key: "Backspace", start: 0 })).toEqual({
    prevented: false,
    applied: undefined,
    sent: false,
  });
  expect(dispatch("- hello", { key: "Backspace", start: 0 })).toEqual({
    prevented: false,
    applied: undefined,
    sent: false,
  });
});

it("strips only empty list prefix on backspace without inserting newlines or numbers", () => {
  expect(unlist("1. ", 3)).toEqual({ value: "", cursor: 0 });
  expect(unlist("  2. ", 5)).toEqual({ value: "", cursor: 0 });
  expect(unlist("- ", 2)).toEqual({ value: "", cursor: 0 });
  expect(unlist("* ", 2)).toEqual({ value: "", cursor: 0 });
  expect(unlist("1. trailing", 3)).toEqual({ value: "trailing", cursor: 0 });
  expect(unlist("1. item\n2. trailing", 11)).toEqual({ value: "1. item\ntrailing", cursor: 8 });
  expect(dispatch("1. ", { key: "Backspace", start: 3 })).toEqual({
    prevented: true,
    applied: { value: "", cursor: 0 },
    sent: false,
  });
  expect(dispatch("  2. ", { key: "Backspace", start: 5 })).toEqual({
    prevented: true,
    applied: { value: "", cursor: 0 },
    sent: false,
  });
  expect(dispatch("- ", { key: "Backspace", start: 2 })).toEqual({
    prevented: true,
    applied: { value: "", cursor: 0 },
    sent: false,
  });
  expect(dispatch("1. trailing", { key: "Backspace", start: 3 })).toEqual({
    prevented: true,
    applied: { value: "trailing", cursor: 0 },
    sent: false,
  });
});

it("never triggers continuation when deleting plain text or modifying backspace", () => {
  expect(unlist("1. item\na", 8)).toBeUndefined();
  expect(unlist("1. a", 4)).toBeUndefined();
  expect(dispatch("1. item\na", { key: "Backspace", start: 8 })).toEqual({
    prevented: false,
    applied: undefined,
    sent: false,
  });
  expect(dispatch("1. a", { key: "Backspace", start: 4 })).toEqual({
    prevented: false,
    applied: undefined,
    sent: false,
  });
  expect(dispatch("1. ", { key: "Backspace", start: 3, meta: true }).prevented).toBe(false);
  expect(dispatch("1. ", { key: "Backspace", start: 3, ctrl: true }).prevented).toBe(false);
  expect(dispatch("1. ", { key: "Backspace", start: 3, alt: true }).prevented).toBe(false);
  expect(dispatch("1. ", { key: "Backspace", start: 2, end: 3 }).prevented).toBe(false);
  expect(dispatch("1. hello", { key: "Delete", start: 8 }).prevented).toBe(false);
});

it("keeps pure Enter continuation and ignores IME composition or modified Enter", () => {
  expect(dispatch("1. hello", { key: "Enter", start: 8 })).toEqual({
    prevented: true,
    applied: { value: "1. hello\n2. ", cursor: 12 },
    sent: false,
  });
  expect(dispatch("1. hello", { key: "Enter", start: 8, alt: true }).prevented).toBe(false);
  expect(dispatch("1. hello", { key: "Enter", start: 8, shift: true }).prevented).toBe(false);
  expect(dispatch("1. hello", { key: "Enter", start: 8, composing: true })).toEqual({
    prevented: false,
    applied: undefined,
    sent: false,
  });
  expect(dispatch("1. ", { key: "Backspace", start: 3, composing: true })).toEqual({
    prevented: false,
    applied: undefined,
    sent: false,
  });
  expect(dispatch("1. ", { key: "Backspace", start: 3, ime: true })).toEqual({
    prevented: false,
    applied: undefined,
    sent: false,
  });
  expect(dispatch("1. ", { key: "Backspace", start: 3, code: 229 })).toEqual({
    prevented: false,
    applied: undefined,
    sent: false,
  });
});

it("never calls continuation outside pure Enter in Composer", () => {
  const source = readFileSync("src/ui/focus/Composer.svelte", "utf8");
  expect(source.match(/\bcontinuation\(/g)).toHaveLength(1);
  expect(source).toContain("unlist(value, area.selectionStart)");
  expect(source).not.toMatch(/oninput=\{[^}]*continuation/);
});
