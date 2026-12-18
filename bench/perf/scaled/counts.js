const words=[]
for(let i=0;i<3000000;i++){words.push("w"+((i*7919)%5003))}
const c=new Map()
for(const w of words){c.set(w,(c.get(w)||0)+1)}
console.log(c.size);console.log(c.get("w1")||0)
