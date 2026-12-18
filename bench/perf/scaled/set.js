const xs=new Array(1000).fill(0)
for(let i=0;i<20000000;i++){xs[i%1000]=i}
console.log(xs[0]);console.log(xs[999])
