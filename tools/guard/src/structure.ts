import type { Config } from "./config.js";
import type { Issue } from "./issue.js";

export function structure(config: Config, files: string[]): Issue[] {
  const allowed = config.files.allowed.map((pattern) => compile(pattern));
  const forbidden = config.files.forbidden.map((pattern) => compile(pattern));
  const issues: Issue[] = [];
  for (const file of files) {
    if (forbidden.some((matcher) => matcher.test(file))) {
      issues.push({ file, rule: "structure", message: "forbidden by guard.json files.forbidden" });
    } else if (!allowed.some((matcher) => matcher.test(file))) {
      issues.push({ file, rule: "structure", message: "not allowed by guard.json files.allowed" });
    }
  }
  for (const pattern of config.files.required) {
    issues.push(...missing(pattern, files));
  }
  return issues;
}

function missing(pattern: string, files: string[]): Issue[] {
  const issues: Issue[] = [];
  for (const concrete of expand(pattern, files)) {
    const matcher = compile(concrete);
    if (files.some((file) => matcher.test(file))) continue;
    issues.push({
      file: concrete,
      rule: "structure",
      message: `required by guard.json files.required ("${pattern}")`,
    });
  }
  return issues;
}

export function compile(pattern: string): RegExp {
  const segments = pattern.split("/");
  const seen = new Set<string>();
  let source = "";
  segments.forEach((segment, index) => {
    const last = index === segments.length - 1;
    if (segment === "**") {
      source += last ? "[^/]+(?:/[^/]+)*" : "(?:[^/]+/)*";
      return;
    }
    source += segment.replace(/\{(\w+)\}|\*|[.+?^$()[\]\\|]/g, (token, name: string | undefined) => {
      if (name) {
        if (seen.has(name)) return `\\k<${name}>`;
        seen.add(name);
        return `(?<${name}>[^/]+)`;
      }
      return token === "*" ? "[^/]*" : `\\${token}`;
    });
    if (!last) source += "/";
  });
  return new RegExp(`^${source}$`);
}

function expand(pattern: string, files: string[]): string[] {
  const segments = pattern.split("/");
  const index = segments.findIndex((segment) => /^\{\w+\}$/.test(segment));
  if (index === -1) return [pattern];
  const prefix = compile(segments.slice(0, index + 1).join("/"));
  const out = new Set<string>();
  for (const file of files) {
    const head = file
      .split("/")
      .slice(0, index + 1)
      .join("/");
    const match = prefix.exec(head);
    if (!match?.groups || file.split("/").length <= index + 1) continue;
    let concrete = pattern;
    for (const [name, value] of Object.entries(match.groups)) concrete = concrete.replaceAll(`{${name}}`, value);
    out.add(concrete);
  }
  return [...out].sort();
}
