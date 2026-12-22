import type { Diagevent, Diagkind } from "@workshop/client";

export interface Probeoptions {
  emit: (kind: Diagkind, fields: Partial<Diagevent>) => void;
  onpreload?: () => void;
  onhide?: () => void;
  longtask?: number;
}

function observe(
  entrytype: string,
  options: Record<string, unknown>,
  handler: (entries: PerformanceEntry[]) => void,
): PerformanceObserver | null {
  if (typeof PerformanceObserver === "undefined") return null;
  try {
    const observer = new PerformanceObserver((list) => handler(list.getEntries()));
    observer.observe({ type: entrytype, buffered: false, ...options } as PerformanceObserverInit);
    return observer;
  } catch {
    return null;
  }
}

export function attachprobes(options: Probeoptions): () => void {
  const cleanups: (() => void)[] = [];
  const floor = options.longtask ?? 50;

  const long = observe("longtask", {}, (entries) => {
    for (const entry of entries) {
      if (entry.duration < floor) continue;
      options.emit("longtask", {
        "duration_ms": Math.round(entry.duration),
        detail: entry.name ? `longtask:${entry.name}` : "longtask",
      });
    }
  });
  if (long) cleanups.push(() => long.disconnect());

  const slow = observe("event", { durationThreshold: 500 }, (entries) => {
    for (const entry of entries) {
      if (entry.duration < 500) continue;
      options.emit("jank", {
        "duration_ms": Math.round(entry.duration),
        detail: `interaction:${entry.name || "event"}`,
      });
    }
  });
  if (slow) cleanups.push(() => slow.disconnect());

  const add = globalThis.addEventListener;
  const remove = globalThis.removeEventListener;
  if (typeof add === "function" && typeof remove === "function") {
    const onerror = (event: Event) => {
      const err = event as ErrorEvent;
      options.emit("error", { detail: err?.message || "window_error" });
    };
    const onreject = (event: Event) => {
      const rej = event as PromiseRejectionEvent;
      const reason = rej?.reason;
      const text = reason instanceof Error ? reason.message : String(reason ?? "unhandled_rejection");
      options.emit("error", { detail: `rejection:${text}` });
    };
    const onpreload = () => {
      options.emit("error", { detail: "vite_preload_error" });
      options.onpreload?.();
    };
    const onhide = () => options.onhide?.();
    add("error", onerror);
    add("unhandledrejection", onreject);
    add("vite:preloadError", onpreload);
    add("pagehide", onhide);
    cleanups.push(() => {
      remove("error", onerror);
      remove("unhandledrejection", onreject);
      remove("vite:preloadError", onpreload);
      remove("pagehide", onhide);
    });
  }

  const doc = globalThis.document;
  if (doc?.addEventListener && doc?.removeEventListener) {
    const onvis = () => {
      if (doc.visibilityState === "hidden") options.onhide?.();
    };
    doc.addEventListener("visibilitychange", onvis);
    cleanups.push(() => doc.removeEventListener("visibilitychange", onvis));
  }

  return () => {
    for (const stop of cleanups) {
      try {
        stop();
      } catch {
        void 0;
      }
    }
  };
}
