import type { Row } from "./rows.ts";

export interface Group {
  count: number;
  cents: number;
}

export function compare(a: string, b: string): number {
  const x = Array.from(a);
  const y = Array.from(b);
  const n = Math.min(x.length, y.length);
  for (let i = 0; i < n; i++) {
    const p = (x[i] as string).codePointAt(0) as number;
    const q = (y[i] as string).codePointAt(0) as number;
    if (p !== q) return p - q;
  }
  return x.length - y.length;
}

export function total(rows: Row[]): number {
  let sum = 0;
  for (const r of rows) sum += r.qty * r.cents;
  return sum;
}

export function groupBy(rows: Row[], key: (r: Row) => string): [string, Group][] {
  const groups = new Map<string, Group>();
  for (const r of rows) {
    const k = key(r);
    let g = groups.get(k);
    if (g === undefined) {
      g = { count: 0, cents: 0 };
      groups.set(k, g);
    }
    g.count++;
    g.cents += r.qty * r.cents;
  }
  return [...groups.entries()].sort((a, b) => compare(a[0], b[0]));
}

export function average(g: Group): number {
  return Math.floor((2 * g.cents + g.count) / (2 * g.count));
}

export function topProducts(rows: Row[], n: number): [string, number][] {
  const all = groupBy(rows, (r) => r.product).map((e): [string, number] => [e[0], e[1].cents]);
  return all.sort((a, b) => b[1] - a[1] || compare(a[0], b[0])).slice(0, n);
}
