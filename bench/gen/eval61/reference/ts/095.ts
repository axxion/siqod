const n = Number(process.argv[2]);
const cols: number[] = new Array(n).fill(0);
function solve(row: number): number {
  if (row === n) return 1;
  let count = 0;
  for (let c = 0; c < n; c++) {
    let safe = true;
    for (let r = 0; r < row; r++) {
      if (cols[r] === c || Math.abs(cols[r] - c) === row - r) {
        safe = false;
        break;
      }
    }
    if (safe) {
      cols[row] = c;
      count += solve(row + 1);
    }
  }
  return count;
}
console.log(solve(0));
