export interface Row {
  date: string;
  region: string;
  product: string;
  qty: number;
  cents: number;
}

function isDigits(s: string): boolean {
  return /^[0-9]+$/.test(s);
}

export function splitFields(line: string): string[] {
  const fields: string[] = [];
  let cur = "";
  let quoted = false;
  let i = 0;
  while (i < line.length) {
    const c = line[i] as string;
    if (quoted) {
      if (c === '"') {
        if (i + 1 < line.length && line[i + 1] === '"') {
          cur += '"';
          i++;
        } else {
          quoted = false;
        }
      } else {
        cur += c;
      }
    } else if (c === '"') {
      quoted = true;
    } else if (c === ",") {
      fields.push(cur);
      cur = "";
    } else {
      cur += c;
    }
    i++;
  }
  fields.push(cur);
  return fields;
}

function parseCents(s: string): number | null {
  const parts = s.trim().split(".");
  const head = parts[0] as string;
  if (parts.length > 2 || !isDigits(head)) return null;
  const whole = Number(head);
  if (parts.length === 1) return whole * 100;
  const frac = parts[1] as string;
  if (!isDigits(frac) || frac.length > 2) return null;
  return whole * 100 + (frac.length === 1 ? Number(frac) * 10 : Number(frac));
}

function parseRow(line: string): Row | null {
  const f = splitFields(line);
  if (f.length !== 5) return null;
  const qty = (f[3] as string).trim();
  const cents = parseCents(f[4] as string);
  const date = (f[0] as string).trim();
  if (!isDigits(qty) || Number(qty) <= 0 || cents === null || Array.from(date).length !== 10) return null;
  return { date, region: (f[1] as string).trim(), product: (f[2] as string).trim(), qty: Number(qty), cents };
}

export function parse(text: string): [Row[], number] {
  const lines = text.replaceAll("\r", "").split("\n");
  const rows: Row[] = [];
  let skipped = 0;
  for (const line of lines.slice(1)) {
    if (line.trim()) {
      const row = parseRow(line);
      if (row === null) skipped++;
      else rows.push(row);
    }
  }
  return [rows, skipped];
}
