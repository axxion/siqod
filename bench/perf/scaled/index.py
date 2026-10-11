xs=list(range(1000))
t=0
for i in range(50000000):
    t+=xs[i%1000]
print(t)
