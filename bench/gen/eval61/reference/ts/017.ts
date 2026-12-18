const s: string = process.argv[2] ?? "";
const match: Record<string, string> = { ")": "(", "]": "[", "}": "{" };
const stack: string[] = [];
let ok = true;
for (const c of s) {
  if ("([{".includes(c)) {
    stack.push(c);
  } else if (c in match) {
    if (stack.pop() !== match[c]) {
      ok = false;
      break;
    }
  }
}
console.log(ok && stack.length === 0);
