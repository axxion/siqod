n=0
for i in range(200000):
    s=f"item-{i}"
    if s.endswith("7"):
        n+=len(s)
print(n)
