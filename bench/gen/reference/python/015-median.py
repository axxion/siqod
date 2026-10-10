import sys

xs = sorted(int(a) for a in sys.argv[1:])
print(xs[(len(xs) - 1) // 2])
