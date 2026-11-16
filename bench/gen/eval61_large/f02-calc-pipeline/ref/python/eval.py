from lexer import CalcError


def divide(x, y):
    if y == 0:
        raise CalcError("division by zero")
    q = abs(x) // abs(y)
    return q if (x < 0) == (y < 0) else -q


def evaluate(n):
    if n[0] == "num":
        return n[1]
    if n[0] == "neg":
        return -evaluate(n[1])
    op = n[0]
    x = evaluate(n[1])
    y = evaluate(n[2])
    if op == "+":
        return x + y
    if op == "-":
        return x - y
    if op == "*":
        return x * y
    if op == "/":
        return divide(x, y)
    if op == "%":
        return x - divide(x, y) * y
    if y < 0:
        raise CalcError("negative exponent")
    return x**y
