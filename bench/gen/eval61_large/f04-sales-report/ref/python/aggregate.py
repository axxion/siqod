from dataclasses import dataclass


@dataclass
class Group:
    count: int = 0
    cents: int = 0


def total(rows):
    return sum(r.qty * r.cents for r in rows)


def group_by(rows, key):
    groups = {}
    for r in rows:
        g = groups.setdefault(key(r), Group())
        g.count += 1
        g.cents += r.qty * r.cents
    return sorted(groups.items())


def average(g):
    return (2 * g.cents + g.count) // (2 * g.count)


def top_products(rows, n):
    all_products = [(name, g.cents) for name, g in group_by(rows, lambda r: r.product)]
    return sorted(all_products, key=lambda e: (-e[1], e[0]))[:n]
