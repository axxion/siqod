import sys

print("true" if sorted(sys.argv[1]) == sorted(sys.argv[2]) else "false")
