import * as fs from "node:fs";
import * as fmt from "./format.ts";
import * as rows from "./rows.ts";

function main(): void {
  const path = process.argv[2] as string;
  let text: string;
  try {
    text = fs.readFileSync(path, "utf-8");
  } catch {
    console.log("error: cannot read " + path);
    return;
  }
  const [rs, skipped] = rows.parse(text);
  for (const line of fmt.report(rs, skipped)) console.log(line);
}

main();
