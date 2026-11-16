import * as catalog from "./catalog.ts";
import type { Item } from "./catalog.ts";
import * as fines from "./fines.ts";

const MAX_LOANS = 3;

export interface Loan {
  item: string;
  member: string;
  due: number;
}

export class Ledger {
  onLoan = new Map<string, Loan>();
  fines = new Map<string, number>();
  errors: string[] = [];
  checkouts = 0;
  returns = 0;
  late = 0;

  countOf(member: string): number {
    let n = 0;
    for (const loan of this.onLoan.values()) {
      if (loan.member === member) n++;
    }
    return n;
  }

  apply(items: Map<string, Item>, no: number, line: string): void {
    const f = line.trim().split(/\s+/);
    const day = f.length === 4 ? dayOf(f[0] as string) : null;
    if (day === null || (f[1] !== "CHECKOUT" && f[1] !== "RETURN")) {
      this.errors.push(`${no}: malformed event`);
      return;
    }
    const member = f[2] as string;
    const id = f[3] as string;
    const item = items.get(id);
    if (item === undefined) {
      this.errors.push(`${no}: unknown item`);
      return;
    }
    if (f[1] === "CHECKOUT") {
      if (this.onLoan.has(id)) {
        this.errors.push(`${no}: already on loan`);
      } else if (this.countOf(member) >= MAX_LOANS) {
        this.errors.push(`${no}: limit reached`);
      } else {
        this.onLoan.set(id, { item: id, member, due: day + catalog.period(item.kind) });
        this.checkouts++;
      }
    } else {
      const loan = this.onLoan.get(id);
      if (loan === undefined) {
        this.errors.push(`${no}: not on loan`);
      } else if (loan.member !== member) {
        this.errors.push(`${no}: wrong member`);
      } else {
        this.onLoan.delete(id);
        this.returns++;
        const days = fines.lateDays(day, loan.due);
        if (days > 0) {
          this.late++;
          this.fines.set(member, (this.fines.get(member) ?? 0) + fines.fine(item.kind, days));
        }
      }
    }
  }
}

export function dayOf(text: string): number | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(text);
  if (m === null) return null;
  const y = Number(m[1]);
  const mo = Number(m[2]);
  const d = Number(m[3]);
  if (y < 1) return null;
  const date = new Date(0);
  date.setUTCFullYear(y, mo - 1, d);
  if (date.getUTCFullYear() !== y || date.getUTCMonth() !== mo - 1 || date.getUTCDate() !== d) return null;
  return Math.round(date.getTime() / 86400000);
}
