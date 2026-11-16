import * as jobs from "./jobs.ts";

async function runChunk(chunk: jobs.Job[]): Promise<jobs.Outcome[]> {
  const out: jobs.Outcome[] = [];
  for (const j of chunk) out.push(await jobs.run(j));
  return out;
}

export async function runAll(js: jobs.Job[], workers: number): Promise<jobs.Outcome[]> {
  const w = Math.max(workers, 1);
  const size = Math.floor(js.length / w);
  const chunks: jobs.Job[][] = [];
  for (let i = 0; i < w; i++) chunks.push(js.slice(i * size, (i + 1) * size));
  const parts = await Promise.all(chunks.map(runChunk));
  return parts.flat();
}
