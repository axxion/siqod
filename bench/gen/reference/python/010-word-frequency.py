import sys
from collections import Counter

counts = Counter(sys.argv[1:])
print(" ".join(f"{w}:{counts[w]}" for w in sorted(counts)))
