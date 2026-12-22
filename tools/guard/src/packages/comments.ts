import { getLeadingCommentRanges, getTrailingCommentRanges, type Node } from "typescript/unstable/ast";
import type { Issue } from "../issue.js";
import type { Package, Source } from "./index.js";

export function comments(pkg: Package, sources: Source[]): Issue[] {
  const issues: Issue[] = [];
  for (const { file, tree } of sources) {
    const found = new Map<number, string>();
    const collect = (ranges: readonly { pos: number; end: number }[] | undefined) => {
      for (const range of ranges ?? []) found.set(range.pos, tree.text.slice(range.pos, range.end));
    };
    const visit = (node: Node): void => {
      collect(getLeadingCommentRanges(tree.text, node.pos));
      collect(getTrailingCommentRanges(tree.text, node.end));
      node.forEachChild(visit);
    };
    visit(tree);
    collect(getLeadingCommentRanges(tree.text, tree.endOfFileToken.pos));
    for (const [, text] of [...found].sort(([left], [right]) => left - right)) {
      const snippet = text.split("\n")[0].slice(0, 60);
      issues.push({ file: pkg.rel(file), rule: "comment", message: `comments are not allowed: ${snippet}` });
    }
  }
  return issues;
}
