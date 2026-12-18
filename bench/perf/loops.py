t=0
for i in range(4000):
    for j in range(4000):
        t+=(i*j)%7
print(t)
