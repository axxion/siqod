import * as fs from "node:fs";
import * as catalog from "./catalog.ts";
import type { Item } from "./catalog.ts";
import * as fines from "./fines.ts";
import * as loans from "./loans.ts";

function isoOf(day: number): string {
  return new Date(day * 86400000).toISOString().slice(0, 10);
}

function report(items: Map<string, Item>, events: string): void {
  const ledger = new loans.Ledger();
  events.split("\n").forEach((line, i) => {
    if (line.trim()) ledger.apply(items, i + 1, line);
  });
  console.log("-- errors --");
  for (const e of ledger.errors) console.log(e);
  console.log("-- on loan --");
  const open = [...ledger.onLoan.values()].sort((a, b) => a.due - b.due || (a.item < b.item ? -1 : a.item > b.item ? 1 : 0));
  for (const x of open) {
    const title = (items.get(x.item) as Item).title;
    console.log(`${x.item} ${title} ${x.member} due ${isoOf(x.due)}`);
  }
  console.log("-- fines --");
  const owed = [...ledger.fines.entries()]
    .filter((m) => m[1] > 0)
    .sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0));
  for (const [member, cents] of owed) console.log(`${member} ${fines.money(cents)}`);
  console.log("-- totals --");
  console.log(`checkouts ${ledger.checkouts}`);
  console.log(`returns ${ledger.returns}`);
  console.log(`late ${ledger.late}`);
}

function main(): void {
  let c: string;
  let e: string;
  try {
    c = fs.readFileSync(process.argv[2] as string, "utf-8");
    e = fs.readFileSync(process.argv[3] as string, "utf-8");
  } catch {
    console.log("error: cannot read input");
    return;
  }
  report(catalog.parse(c), e);
}

main();
