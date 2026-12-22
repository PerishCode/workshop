import { describe, expect, it } from "vitest";
import { baroption, donutoption, formatvalue, splitoption, streakoption } from "@/builders";

describe("formatvalue", () => {
  it("formats tokens, durations, percentages, and counts", () => {
    expect(formatvalue(14800, "tokens")).toBe("14.8K");
    expect(formatvalue(0, "duration")).toBe("0s");
    expect(formatvalue(420, "duration")).toBe("420ms");
    expect(formatvalue(2400, "duration")).toBe("2.4s");
    expect(formatvalue(125000, "duration")).toBe("2m 5s");
    expect(formatvalue(84.4, "percent")).toBe("84%");
    expect(formatvalue(1250, "count")).toBe("1.3K");
  });
});

describe("builders", () => {
  it("builds horizontal stacked bar options with token colors and tooltip formatter", () => {
    const option = baroption({
      categories: ["gpt-6.3-astra", "gemini-4-neon"],
      horizontal: true,
      stacked: true,
      unit: "tokens",
      series: [
        { name: "Input", data: [1200, 800], tone: "accent", meta: ["3 turns", "2 turns"] },
        { name: "Cached", data: [600, 400], tone: "ok" },
      ],
    }) as Record<string, unknown>;
    const series = option.series as Array<Record<string, unknown>>;
    expect(series).toHaveLength(2);
    expect(series[0].stack).toBe("total");
    expect((series[0].itemStyle as Record<string, unknown>).color).toBe("var(--accent)");
    expect((series[1].itemStyle as Record<string, unknown>).color).toBe("var(--ok)");
    expect((option.yAxis as Record<string, unknown>).type).toBe("category");
    const tooltip = option.tooltip as { formatter: (params: unknown) => string };
    const html = tooltip.formatter([
      { axisValueLabel: "gpt-6.3-astra", seriesName: "Input", value: 1200, seriesIndex: 0, dataIndex: 0, marker: "• " },
    ]);
    expect(html).toContain("1.2K");
    expect(html).toContain("3 turns");
  });

  it("builds donut options with center KPI title and item colors", () => {
    const option = donutoption({
      items: [
        { name: "Input", value: 5000, tone: "accent" },
        { name: "Cached", value: 3000, tone: "ok" },
        { name: "Output", value: 2000, tone: "warn" },
      ],
      total: "10K",
      caption: "total",
      unit: "tokens",
    }) as Record<string, unknown>;
    expect((option.title as Record<string, unknown>).text).toBe("10K");
    expect((option.title as Record<string, unknown>).subtext).toBe("total");
    const series = option.series as Array<Record<string, unknown>>;
    expect(series[0].type).toBe("pie");
    expect(series[0].radius).toEqual(["56%", "78%"]);
    const tooltip = option.tooltip as { formatter: (param: unknown) => string };
    expect(tooltip.formatter({ name: "Cached", value: 3000, percent: 30 })).toContain("3K");
  });

  it("builds streak options from categories, buckets, and matrices", () => {
    const catopt = streakoption({
      categories: [
        { category: "shell", ops: 8, ge3ops: 5, duration: 12000, waves: 2.5 },
        { category: "verify", ops: 4, ge3ops: 3, duration: 6000, waves: 1.5 },
      ],
    }) as Record<string, unknown>;
    const catseries = catopt.series as Array<Record<string, unknown>>;
    expect(catseries.map((row) => row.name)).toEqual(["Base (1-2 ops)", "Streak (3+ ops)"]);
    expect(catseries[0].data).toEqual([3, 1]);
    expect(catseries[1].data).toEqual([5, 3]);

    const bucketopt = streakoption({
      buckets: [
        { bucket: "1", streaks: 2, ops: 2, duration: 1000, ratio: 0.2 },
        { bucket: "2-3", streaks: 3, ops: 7, duration: 2500, ratio: 0.3 },
        { bucket: "4-6", streaks: 1, ops: 5, duration: 4000, ratio: 0.5 },
        { bucket: "7+", streaks: 1, ops: 8, duration: 9000, ratio: 0.8 },
      ],
    }) as Record<string, unknown>;
    expect((bucketopt.xAxis as Record<string, unknown>).data).toEqual(["1", "2-3", "4-6", "7+"]);
    const bucketseries = bucketopt.series as Array<Record<string, unknown>>;
    expect((bucketseries[0].itemStyle as Record<string, unknown>).color).toBe("var(--accent)");
    const streakbars = bucketseries[1].data as Array<{ value: number; "itemStyle": { color: string } }>;
    expect(streakbars.map((bar) => bar.itemStyle.color)).toEqual([
      "var(--ok)",
      "var(--accent)",
      "var(--warn)",
      "var(--danger)",
    ]);

    const matrix = {
      categories: ["shell", "edit"],
      series: [
        { name: "1", data: [2, 3], tone: "ok" as const },
        { name: "7+", data: [7, 0], tone: "danger" as const },
      ],
    };
    const matopt = streakoption({ matrix }) as Record<string, unknown>;
    expect(matopt.series as Array<Record<string, unknown>>).toHaveLength(2);
  });

  it("builds split options for stacked share and unstacked comparisons", () => {
    const stacked = splitoption({
      items: [
        { label: "Exec", value: 4000, tone: "ok" },
        { label: "Settle lag", value: 1000, tone: "warn" },
      ],
      unit: "percent",
      stacked: true,
    }) as Record<string, unknown>;
    const series = stacked.series as Array<Record<string, unknown>>;
    expect(series[0].data).toEqual([80]);
    expect(series[1].data).toEqual([20]);

    const list = splitoption({
      items: [
        { label: "Avg Exec", value: 4000, detail: "80%" },
        { label: "P90 Cycle", value: 9000, detail: "9s" },
      ],
      unit: "duration",
      stacked: false,
    }) as Record<string, unknown>;
    expect((list.yAxis as Record<string, unknown>).data).toEqual(["Avg Exec", "P90 Cycle"]);
  });
});
