import {
  isBindingElement,
  isClassDeclaration,
  isClassExpression,
  isEnumDeclaration,
  isEnumMember,
  isFunctionDeclaration,
  isFunctionExpression,
  isGetAccessorDeclaration,
  isIdentifier,
  isImportDeclaration,
  isImportEqualsDeclaration,
  isInterfaceDeclaration,
  isMethodDeclaration,
  isMethodSignatureDeclaration,
  isObjectLiteralExpression,
  isParameterDeclaration,
  isPropertyDeclaration,
  isPropertySignatureDeclaration,
  isSetAccessorDeclaration,
  isTypeAliasDeclaration,
  isTypeParameterDeclaration,
  isVariableDeclaration,
  type Node,
} from "typescript/unstable/ast";
import type { Issue } from "../issue.js";
import type { Package, Source } from "./index.js";

export function names(pkg: Package, sources: Source[]): Issue[] {
  const issues: Issue[] = [];
  const patterns = pkg.config.names;
  for (const { file, tree, scanned } of sources) {
    if (!scanned) continue;
    const visit = (node: Node): void => {
      if (isImportDeclaration(node) || isImportEqualsDeclaration(node)) return;
      const found = declared(node, patterns);
      if (found && isIdentifier(found.name) && !found.pattern.test(found.name.text)) {
        issues.push({ file: pkg.rel(file), rule: "identifier", message: `"${found.name.text}" must be a single word` });
      }
      node.forEachChild(visit);
    };
    tree.forEachChild(visit);
  }
  return issues;
}

function declared(node: Node, patterns: { value: RegExp; type: RegExp }): { name: Node; pattern: RegExp } | undefined {
  if (
    isClassDeclaration(node) ||
    isClassExpression(node) ||
    isInterfaceDeclaration(node) ||
    isTypeAliasDeclaration(node) ||
    isEnumDeclaration(node) ||
    isEnumMember(node) ||
    isTypeParameterDeclaration(node)
  ) {
    return node.name ? { name: node.name, pattern: patterns.type } : undefined;
  }
  if (isMethodDeclaration(node) && node.parent && isObjectLiteralExpression(node.parent)) return undefined;
  if (
    isVariableDeclaration(node) ||
    isParameterDeclaration(node) ||
    isBindingElement(node) ||
    isFunctionDeclaration(node) ||
    isFunctionExpression(node) ||
    isPropertyDeclaration(node) ||
    isMethodDeclaration(node) ||
    isGetAccessorDeclaration(node) ||
    isSetAccessorDeclaration(node) ||
    isPropertySignatureDeclaration(node) ||
    isMethodSignatureDeclaration(node)
  ) {
    return node.name ? { name: node.name, pattern: patterns.value } : undefined;
  }
  return undefined;
}
