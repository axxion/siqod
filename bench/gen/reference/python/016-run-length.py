import sys
from itertools import groupby

print("".join(c + str(len(list(g))) for c, g in groupby(sys.argv[1])))
