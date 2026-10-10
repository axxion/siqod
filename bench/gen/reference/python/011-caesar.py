import sys

k = int(sys.argv[1])
out = ""
for c in sys.argv[2]:
    if "a" <= c <= "z":
        out += chr((ord(c) - 97 + k) % 26 + 97)
    else:
        out += c
print(out)
