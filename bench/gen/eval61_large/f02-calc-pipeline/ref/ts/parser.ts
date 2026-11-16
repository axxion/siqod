import { CalcError } from "./lexer.ts";
import type { Token } from "./lexer.ts";

export type Node =
  | { kind: "num"; value: bigint }
  | { kind: "neg"; operand: Node }
  | { kind: "bin"; op: string; left: Node; right: Node };

function unexpected(ts: Token[], i: number): CalcError {
  const t = ts[i];
  if (t === undefined) return new CalcError("unexpected end of input");
  return new CalcError(`unexpected '${t.text}' at ${t.pos}`);
}

class Parser {
  ts: Token[];
  i = 0;

  constructor(ts: Token[]) {
    this.ts = ts;
  }

  isOp(ops: string): boolean {
    const t = this.ts[this.i];
    return t !== undefined && t.kind === "op" && ops.includes(t.text);
  }

  parse(): Node {
    const n = this.expr();
    if (this.i < this.ts.length) throw unexpected(this.ts, this.i);
    return n;
  }

  expr(): Node {
    let left = this.term();
    while (this.isOp("+-")) {
      const op = (this.ts[this.i] as Token).text;
      this.i++;
      left = { kind: "bin", op, left, right: this.term() };
    }
    return left;
  }

  term(): Node {
    let left = this.unary();
    while (this.isOp("*/%")) {
      const op = (this.ts[this.i] as Token).text;
      this.i++;
      left = { kind: "bin", op, left, right: this.unary() };
    }
    return left;
  }

  unary(): Node {
    if (this.isOp("-")) {
      this.i++;
      return { kind: "neg", operand: this.unary() };
    }
    return this.power();
  }

  power(): Node {
    const base = this.atom();
    if (this.isOp("^")) {
      this.i++;
      return { kind: "bin", op: "^", left: base, right: this.unary() };
    }
    return base;
  }

  atom(): Node {
    const t = this.ts[this.i];
    if (t === undefined) throw unexpected(this.ts, this.i);
    if (t.kind === "num") {
      this.i++;
      return { kind: "num", value: BigInt(t.text) };
    }
    if (t.kind === "open") {
      this.i++;
      const inner = this.expr();
      if (this.ts[this.i]?.kind === "close") {
        this.i++;
        return inner;
      }
    }
    throw unexpected(this.ts, this.i);
  }
}

export function parse(ts: Token[]): Node {
  return new Parser(ts).parse();
}
