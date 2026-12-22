import path from "node:path";
import {
  isCallExpression,
  isExportDeclaration,
  isImportDeclaration,
  isStringLiteral,
  type Node,
  type SourceFile,
  SyntaxKind,
} from "typescript/unstable/ast";
import type { Issue } from "../issue.js";
import type { Package, Source } from "./index.js";

export function imports(pkg: Package, sources: Source[]): Issue[] {
  const src = path.join(pkg.dir, "src");
  const tests = path.join(pkg.dir, "tests") + path.sep;
  const issues: Issue[] = [];
  for (const { file, tree } of sources) {
    if (!file.startsWith(tests)) continue;
    issues.push(...check(pkg, src, file, tree));
  }
  return issues;
}

function check(pkg: Package, src: string, file: string, tree: SourceFile): Issue[] {
  const issues: Issue[] = [];
  for (const specifier of specifiers(tree)) {
    if (!specifier.startsWith(".")) continue;
    const target = path.resolve(path.dirname(file), specifier);
    if (target !== src && !target.startsWith(src + path.sep)) continue;
    issues.push({
      file: pkg.rel(file),
      rule: "tests-import",
      message: `import source via "@/…" instead of "${specifier}"`,
    });
  }
  return issues;
}

function specifiers(tree: SourceFile): string[] {
  const out: string[] = [];
  const visit = (node: Node): void => {
    if (
      (isImportDeclaration(node) || isExportDeclaration(node)) &&
      node.moduleSpecifier &&
      isStringLiteral(node.moduleSpecifier)
    ) {
      out.push(node.moduleSpecifier.text);
    } else if (isCallExpression(node) && node.expression.kind === SyntaxKind.ImportKeyword) {
      const [first] = node.arguments;
      if (first && isStringLiteral(first)) out.push(first.text);
    }
    node.forEachChild(visit);
  };
  tree.forEachChild(visit);
  return out;
}
