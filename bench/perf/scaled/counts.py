words=[]
for i in range(3000000):
    words.append("w%d"%((i*7919)%5003))
c={}
for w in words:
    c[w]=c.get(w,0)+1
print(len(c))
print(c.get("w1",0))
