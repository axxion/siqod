import { CalcError } from "./lexer.ts";
import type { Node } from "./parser.ts";

function abs(x: bigint): bigint {
  return x < 0n ? -x : x;
}

function divide(x: bigint, y: bigint): bigint {
  if (y === 0n) throw new CalcError("division by zero");
  const q = abs(x) / abs(y);
  return x < 0n === y < 0n ? q : -q;
}

export function evaluate(n: Node): bigint {
  if (n.kind === "num") return n.value;
  if (n.kind === "neg") return -evaluate(n.operand);
  const x = evaluate(n.left);
  const y = evaluate(n.right);
  switch (n.op) {
    case "+":
      return x + y;
    case "-":
      return x - y;
    case "*":
      return x * y;
    case "/":
      return divide(x, y);
    case "%":
      return x - BigInt(Math.trunc(Number(x) / Number(y))) * y;
    default:
      if (y < 0n) throw new CalcError("negative exponent");
      return x ** y;
  }
}
