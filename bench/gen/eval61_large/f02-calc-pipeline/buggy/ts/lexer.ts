export class CalcError extends Error {}

export interface Token {
  kind: "num" | "op" | "open" | "close";
  text: string;
  pos: number;
}

function isDigit(c: string): boolean {
  return c >= "0" && c <= "9";
}

export function lex(source: string): Token[] {
  const s = Array.from(source);
  const out: Token[] = [];
  let i = 0;
  while (i < s.length) {
    const c = s[i] as string;
    if (c === " " || c === "\t") {
      i++;
    } else if (isDigit(c)) {
      let j = i;
      while (j < s.length && isDigit(s[j] as string)) j++;
      out.push({ kind: "num", text: s.slice(i, j).join(""), pos: i + 1 });
      i = j;
    } else if ("+-*/%^".includes(c)) {
      out.push({ kind: "op", text: c, pos: i + 1 });
      i++;
    } else if (c === "(") {
      out.push({ kind: "open", text: c, pos: i + 1 });
      i++;
    } else if (c === ")") {
      out.push({ kind: "close", text: c, pos: i + 1 });
      i++;
    } else {
      throw new CalcError(`bad character '${c}' at ${i + 1}`);
    }
  }
  return out;
}
