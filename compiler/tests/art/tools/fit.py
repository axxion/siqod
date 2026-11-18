import os
import mpmath as mp
mp.mp.prec = 400


def fit(f, a, b, deg):
    """Chebyshev interpolation of f on [a,b], degree deg, as monomial coefficients (mp)."""
    n = deg + 1
    nodes = [(a + b) / 2 + (b - a) / 2 * mp.cos(mp.pi * (2 * k + 1) / (2 * n)) for k in range(n)]
    A = mp.matrix(n, n)
    y = mp.matrix(n, 1)
    for i, z in enumerate(nodes):
        for j in range(n):
            A[i, j] = z ** j
        y[i] = f(z)
    c = mp.lu_solve(A, y)
    return [c[j] for j in range(n)]


def err(f, c, a, b, m=400):
    e = mp.mpf(0)
    for i in range(m + 1):
        z = a + (b - a) * i / m
        if z == 0:
            z = mp.mpf(10) ** -30
        v = sum(c[j] * z ** j for j in range(len(c)))
        e = max(e, abs(v - f(z)))
    return e
