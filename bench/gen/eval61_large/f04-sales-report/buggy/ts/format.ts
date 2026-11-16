import * as aggregate from "./aggregate.ts";
import type { Row } from "./rows.ts";

function money(cents: number): string {
  return `${Math.floor(cents / 100)}.${String(cents % 100).padStart(2, "0")}`;
}

export function report(rows: Row[], skipped: number): string[] {
  const out = [`rows: ${rows.length} (skipped ${skipped})`, "revenue: " + money(aggregate.total(rows)), "-- regions --"];
  for (const [name, g] of aggregate.groupBy(rows, (r) => r.region)) {
    out.push(`${name}: ${g.count} orders, revenue ${money(g.cents)}, avg ${money(aggregate.average(g))}`);
  }
  out.push("-- months --");
  for (const [name, g] of aggregate.groupBy(rows, (r) => Array.from(r.date).slice(0, 7).join(""))) {
    out.push(`${name}: ${money(g.cents)}`);
  }
  out.push("-- top products --");
  aggregate.topProducts(rows, 3).forEach(([name, cents], i) => {
    out.push(`${i + 1}. ${name} ${money(cents)}`);
  });
  return out;
}
