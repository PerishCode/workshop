import { readFileSync } from "node:fs";
import { render } from "svelte/server";
import { expect, it } from "vitest";
import { Chart, baroption } from "@/index";

const option = baroption({ categories: ["a"], series: [{ name: "Ops", data: [1] }] });
const source = readFileSync("src/Chart.svelte", "utf8");

it("prefers the loading state over the empty placeholder while data is pending", () => {
  const body = render(Chart, { props: { option, empty: true, loading: true, emptytext: "No telemetry" } }).body;
  expect(body).toContain('aria-busy="true"');
  expect(body).toContain("Loading chart");
  expect(body).not.toContain("No telemetry");
});

it("still shows the empty placeholder once loading settles", () => {
  const body = render(Chart, { props: { option, empty: true, emptytext: "No telemetry" } }).body;
  expect(body).toContain("No telemetry");
  expect(body).not.toContain("Loading chart");
});

it("mounts through a stable click forwarder so new handlers never remount the chart", () => {
  expect(source).toContain("onclick: forward");
  expect(source).toContain("clickref = onclick");
  expect(source).toContain("clickref?.(params)");
  expect(source).not.toMatch(/const handler = onclick/);
});
