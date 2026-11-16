export interface Item {
  id: string;
  title: string;
  kind: string;
}

const PERIODS = new Map<string, number>([
  ["book", 21],
  ["dvd", 7],
  ["magazine", 7],
]);
const RATES = new Map<string, number>([
  ["book", 10],
  ["dvd", 100],
  ["magazine", 5],
]);

export function parse(text: string): Map<string, Item> {
  const items = new Map<string, Item>();
  for (const line of text.split("\n")) {
    const parts = line.trim().split("|");
    if (parts.length === 3 && PERIODS.has((parts[2] as string).trim())) {
      const id = (parts[0] as string).trim();
      items.set(id, { id, title: (parts[1] as string).trim(), kind: (parts[2] as string).trim() });
    }
  }
  return items;
}

export function period(kind: string): number {
  return PERIODS.get(kind) ?? 0;
}

export function rate(kind: string): number {
  return RATES.get(kind) ?? 0;
}
