export const advised = [
  "structure",
  "comment",
  "identifier",
  "file-name",
  "file-length",
  "directory-size",
  "path-depth",
  "markdown-length",
  "markdown-link",
  "skill-orphan",
  "skill-frontmatter",
  "skill-binding",
  "skill-script",
  "tests-import",
  "tests-alias",
  "package-program",
  "dependency-version",
  "rust-shape",
  "rust-comments",
  "rust-layers",
  "web-style",
  "web-html",
  "web-layers",
  "bone-isolation",
  "ui-tokens",
  "ui-root",
  "ui-rooms",
  "indent",
  "format",
  "swift-shape",
  "swift-comments",
  "swift-color",
  "swift-layers",
  "swift-hygiene",
] as const;

export const rules = ["guard-config", ...advised] as const;

export type Rule = (typeof rules)[number];

export type Issue = {
  file: string;
  rule: Rule;
  message: string;
};
