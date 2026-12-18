from collections import Counter
words=[f"w{(i*7919)%5003}" for i in range(300000)]
c=Counter(words)
print(len(c))
print(c.get("w1",0))
