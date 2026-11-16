export interface Job {
  id: number;
  kind: string;
  args: string[];
}

export interface Outcome {
  id: number;
  ok: boolean;
  text: string;
}

export function parse(text: string): Job[] {
  const out: Job[] = [];
  for (const line of text.split("\n")) {
    const trimmed = line.trim();
    const f = trimmed === "" ? [] : trimmed.split(/\s+/);
    const head = f[0] as string;
    if (f.length >= 2 && !head.startsWith("#") && /^[+-]?[0-9]+$/.test(head)) {
      out.push({ id: Number(head), kind: f[1] as string, args: f.slice(2) });
    }
  }
  return out;
}

function fib(n: number): string {
  let a = 0n;
  let b = 1n;
  for (let i = 0; i < n; i++) [a, b] = [b, a + b];
  return a.toString();
}

function toInt(args: string[]): number | null {
  if (args.length !== 1) return null;
  const a = args[0] as string;
  return /^[+-]?[0-9]+$/.test(a) ? Number(a) : null;
}

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

export async function run(j: Job): Promise<Outcome> {
  const n = toInt(j.args);
  if (j.kind === "upper") return { id: j.id, ok: true, text: j.args.join(" ").toUpperCase() };
  if (j.kind === "fail") return { id: j.id, ok: false, text: j.args.join(" ") };
  if (j.kind !== "sleep" && j.kind !== "sum" && j.kind !== "fib") {
    return { id: j.id, ok: false, text: "unknown job kind " + j.kind };
  }
  if (n === null || (j.kind === "fib" && !(n >= 0 && n <= 90))) return { id: j.id, ok: false, text: "bad argument" };
  if (j.kind === "sleep") {
    await sleep(n);
    return { id: j.id, ok: true, text: `slept ${n}` };
  }
  if (j.kind === "sum") {
    let total = 0;
    for (let i = 1; i <= n; i++) total += i;
    return { id: j.id, ok: true, text: String(total) };
  }
  return { id: j.id, ok: true, text: fib(n) };
}
