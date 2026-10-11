let x=12345,xs=[]
for(let i=0;i<3000000;i++){x=(Math.imul(x,1103515245)+12345)&2147483647;xs.push(x)}
const s=Float64Array.from(xs).sort()
console.log(s[0]);console.log(s[1500000])
