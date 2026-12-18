import sys

s = sys.argv[1]
print("true" if s == s[::-1] else "false")
