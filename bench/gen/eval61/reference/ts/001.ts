const nums: number[] = process.argv.slice(2).map(Number);
console.log(nums.reduce((a, b) => a + b, 0));
