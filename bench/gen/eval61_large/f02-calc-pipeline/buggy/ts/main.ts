import * as fs from "node:fs";
import { evaluate } from "./eval.ts";
import { CalcError, lex } from "./lexer.ts";
import { parse } from "./parser.ts";

function calc(line: string): bigint {
  return evaluate(parse(lex(line)));
}

function out(s: string): void {
  fs.writeSync(1, s + "\n");
}

function main(): void {
  const path = process.argv[2] as string;
  let text: string;
  try {
    text = fs.readFileSync(path, "utf-8");
  } catch {
    out("error: cannot read " + path);
    return;
  }
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    if (line && !line.startsWith("#")) {
      try {
        out(calc(line).toString());
      } catch (e) {
        if (e instanceof CalcError) out("error: " + e.message);
        else throw e;
      }
    }
  }
}

main();
