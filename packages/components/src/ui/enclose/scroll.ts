export type Metrics = {
  top: number;
  height: number;
  client: number;
};

export const threshold = 80;
export const edge = 120;

export function distance(metrics: Metrics): number {
  return Math.max(0, metrics.height - metrics.client - metrics.top);
}

export function pinned(metrics: Metrics, limit = threshold): boolean {
  return distance(metrics) <= limit;
}

export function neartop(metrics: Metrics, limit = edge): boolean {
  return metrics.top <= limit;
}

export function nearbottom(metrics: Metrics, limit = edge): boolean {
  return distance(metrics) <= limit;
}

export function anchoroffset(before: number, after: number, top: number): number {
  return top + Math.max(0, after - before);
}

export function nextscroll(
  metrics: Metrics,
  last: number,
  was: boolean,
  jumping: boolean,
  limit = threshold,
): { pinned: boolean; jumping: boolean } {
  if (metrics.top < last) return { pinned: false, jumping: false };
  if (pinned(metrics, limit)) return { pinned: true, jumping: false };
  if (jumping) return { pinned: true, jumping: true };
  return { pinned: was, jumping: false };
}
