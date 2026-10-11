xs=[0]*1000
for i in range(20000000):
    xs[i%1000]=i
print(xs[0])
print(xs[999])
