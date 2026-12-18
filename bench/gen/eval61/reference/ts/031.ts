const nums = process.argv.slice(2).map(Number);
nums.sort((a, b) => a - b);
console.log(nums.join(" "));
