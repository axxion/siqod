import * as catalog from "./catalog.ts";

const CAP = 2500;

export function lateDays(returned: number, due: number): number {
  return returned >= due ? returned - due : 0;
}

export function fine(kind: string, days: number): number {
  return Math.min(days * catalog.rate(kind), CAP);
}

export function money(cents: number): string {
  return `${Math.floor(cents / 100)}.${String(cents % 100).padStart(2, "0")}`;
}
