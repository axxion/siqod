import bigint
from bigint import Big


def small(b, limit):
    if b.neg or len(b.mag) > 1:
        return None
    n = b.mag[0] if b.mag else 0
    return n if n <= limit else None


def power(base, e):
    result = Big.from_int(1)
    while e > 0:
        if e % 2 == 1:
            result = bigint.mul(result, base)
        base = bigint.mul(base, base)
        e //= 2
    return result


def evaluate(line):
    st = []
    for tok in line.split():
        if tok in ("+", "-", "*", "pow", "max"):
            if len(st) < 2:
                raise ValueError("stack underflow")
            b = st.pop()
            a = st.pop()
            if tok == "+":
                st.append(bigint.add(a, b))
            elif tok == "-":
                st.append(bigint.sub(a, b))
            elif tok == "*":
                st.append(bigint.mul(a, b))
            elif tok == "max":
                st.append(a if bigint.cmp(a, b) >= 0 else b)
            else:
                e = small(b, 10000)
                if e is None:
                    raise ValueError("bad exponent")
                st.append(power(a, e))
        elif tok in ("neg", "abs", "fact"):
            if not st:
                raise ValueError("stack underflow")
            a = st.pop()
            if tok == "neg":
                st.append(a.negate())
            elif tok == "abs":
                st.append(a.negate() if a.neg else a)
            else:
                n = small(a, 2000)
                if n is None:
                    raise ValueError("bad factorial")
                r = Big.from_int(1)
                for i in range(2, n + 1):
                    r = bigint.mul(r, Big.from_int(i))
                st.append(r)
        else:
            v = Big.parse(tok)
            if v is None:
                raise ValueError("unknown token " + tok)
            st.append(v)
    if len(st) != 1:
        raise ValueError("empty expression" if not st else "leftover values")
    return st[0]
