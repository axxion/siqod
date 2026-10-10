import sys

pairs = {")": "(", "]": "[", "}": "{"}
stack = []
ok = True
for c in sys.argv[1]:
    if c in pairs:
        if not stack or stack.pop() != pairs[c]:
            ok = False
            break
    else:
        stack.append(c)
print("true" if ok and not stack else "false")
