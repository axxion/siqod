const chars = [...process.argv[2]];
const out: string[] = [];
function permute(used: boolean[], cur: string): void {
  if (cur.length === chars.length) {
    out.push(cur);
    return;
  }
  for (let i = 0; i < chars.length; i++) {
    if (!used[i]) {
      used[i] = true;
      permute(used, cur + chars[i]);
      used[i] = false;
    }
  }
}
permute(new Array(chars.length).fill(false), "");
out.sort();
console.log(out.join(" "));
