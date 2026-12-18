let p={x:0,y:1}
for(let i=0;i<200000000;i++){p={x:(p.x+p.y)%1000003,y:p.y+1}}
console.log(p.x)
