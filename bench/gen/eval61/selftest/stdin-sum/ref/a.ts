import { readFileSync } from "node:fs";
const words: string[] = readFileSync(0, "utf8").split(/\s+/).filter((w) => w.length > 0);
console.log(words.map(Number).reduce((a, b) => a + b, 0));
