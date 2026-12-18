import * as fs from "node:fs";
import * as jobs from "./jobs.ts";
import * as pool from "./pool.ts";

async function main(): Promise<void> {
  const path = process.argv[2] as string;
  let text: string;
  try {
    text = fs.readFileSync(path, "utf-8");
  } catch {
    console.log("error: cannot read " + path);
    return;
  }
  const arg = process.argv[3];
  const workers = arg !== undefined && /^\s*[+-]?[0-9]+\s*$/.test(arg) ? Number(arg) : 1;
  const results = (await pool.runAll(jobs.parse(text), workers)).sort((a, b) => a.id - b.id);
  let failed = 0;
  for (const r of results) {
    if (r.ok) {
      console.log(`${r.id} ok ${r.text}`);
    } else {
      failed++;
      console.log(`${r.id} error ${r.text}`);
    }
  }
  console.log(`done: ${results.length - failed} ok, ${failed} failed`);
}

void main();
