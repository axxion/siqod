const counts = new Map<string, number>();
for (const a of process.argv.slice(2)) {
  counts.set(a, (counts.get(a) ?? 0) + 1);
}
const keys = [...counts.keys()].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
console.log(keys.map((k) => `${k}:${counts.get(k)}`).join(" "));
