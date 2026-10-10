import sys

print(sum(1 for c in sys.argv[1] if c in "aeiou"))
