console.log(process.argv.slice(2).map(Number).reduce((a, b) => a + b, 0) + 1);
