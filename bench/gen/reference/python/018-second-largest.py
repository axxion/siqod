import sys

xs = sorted(set(int(a) for a in sys.argv[1:]))
print(xs[-2] if len(xs) >= 2 else "none")
