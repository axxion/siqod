const a = [...process.argv[2]];
const b = [...process.argv[3]];
let prev: number[] = Array.from({ length: b.length + 1 }, (_, j) => j);
for (let i = 1; i <= a.length; i++) {
  const cur: number[] = [i];
  for (let j = 1; j <= b.length; j++) {
    cur[j] = Math.min(prev[j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1), prev[j] + 1, cur[j - 1] + 1);
  }
  prev = cur;
}
console.log(prev[b.length]);
