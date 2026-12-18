let n = Number(process.argv[2]);
const out: number[] = [];
for (let d = 2; d * d <= n; d++) {
  while (n % d === 0) {
    out.push(d);
    n /= d;
  }
}
if (n > 1) out.push(n);
console.log(out.join(" "));
