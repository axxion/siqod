let n = Number(process.argv[2]);
const table: [number, string][] = [[1000, "M"], [900, "CM"], [500, "D"], [400, "CD"], [100, "C"], [90, "XC"], [50, "L"], [40, "XL"], [10, "X"], [9, "IX"], [5, "V"], [4, "IV"], [1, "I"]];
let out = "";
for (const [v, s] of table) {
  while (n >= v) {
    out += s;
    n -= v;
  }
}
console.log(out);
