BASE = 1000000


class Big:
    def __init__(self, neg, mag):
        while mag and mag[-1] == 0:
            mag.pop()
        self.mag = mag
        self.neg = neg and bool(mag)

    @staticmethod
    def from_int(n):
        mag = []
        x = abs(n)
        while x > 0:
            mag.append(x % BASE)
            x //= BASE
        return Big(n < 0, mag)

    @staticmethod
    def parse(s):
        neg = s.startswith("-")
        digits = s[1:] if neg else s
        if not digits or not all(c in "0123456789" for c in digits):
            return None
        mag = []
        end = len(digits)
        while end > 0:
            start = max(0, end - 6)
            mag.append(int(digits[start:end]))
            end = start
        return Big(neg, mag)

    def __str__(self):
        if not self.mag:
            return "0"
        s = str(self.mag[-1]) + "".join("%06d" % d for d in reversed(self.mag[:-1]))
        return "-" + s if self.neg else s

    def negate(self):
        return Big(not self.neg, list(self.mag))


def cmp_mag(a, b):
    if len(a) != len(b):
        return -1 if len(a) < len(b) else 1
    for x, y in zip(reversed(a), reversed(b)):
        if x != y:
            return -1 if x < y else 1
    return 0


def add_mag(a, b):
    r = []
    carry = 0
    for i in range(max(len(a), len(b))):
        s = carry + (a[i] if i < len(a) else 0) + (b[i] if i < len(b) else 0)
        r.append(s % BASE)
        carry = s // BASE
    if carry:
        r.append(carry)
    return r


def sub_mag(a, b):
    r = []
    borrow = 0
    for i in range(len(a)):
        d = a[i] - borrow - (b[i] if i < len(b) else 0)
        borrow = 1 if d < 0 else 0
        r.append(d + BASE if d < 0 else d)
    return r


def mul_mag(a, b):
    r = [0] * (len(a) + len(b))
    for i, x in enumerate(a):
        carry = 0
        for j, y in enumerate(b):
            cur = r[i + j] + x * y + carry
            r[i + j] = cur % BASE
            carry = cur // BASE
        k = i + len(b)
        while carry:
            cur = r[k] + carry
            r[k] = cur % BASE
            carry = cur // BASE
            k += 1
    return r


def add(a, b):
    if a.neg == b.neg:
        return Big(a.neg, add_mag(a.mag, b.mag))
    c = cmp_mag(a.mag, b.mag)
    if c == 0:
        return Big(False, [])
    if c > 0:
        return Big(a.neg, sub_mag(a.mag, b.mag))
    return Big(b.neg, sub_mag(b.mag, a.mag))


def sub(a, b):
    return add(a, b.negate())


def mul(a, b):
    return Big(a.neg != b.neg, mul_mag(a.mag, b.mag))


def cmp(a, b):
    if a.neg != b.neg:
        return -1 if a.neg else 1
    c = cmp_mag(a.mag, b.mag)
    return -c if a.neg else c
