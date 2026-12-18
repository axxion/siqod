import sys

n = int(sys.argv[1])
while n >= 10:
    n = sum(int(d) for d in str(n))
print(n)
