const m=new Map()
for(let i=0;i<5000;i++){m.set(i*7,i)}
let t=0
for(let i=0;i<10000000;i++){t+=m.get((i*13)%35000)||0}
console.log(t)
