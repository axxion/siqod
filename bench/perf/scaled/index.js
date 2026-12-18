const xs=[];for(let i=0;i<1000;i++)xs.push(i)
let t=0
for(let i=0;i<50000000;i++){t+=xs[i%1000]}
console.log(t)
