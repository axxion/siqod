import aggregate


def money(cents):
    return "%d.%02d" % (cents // 100, cents % 100)


def report(rows, skipped):
    out = ["rows: %d (skipped %d)" % (len(rows), skipped), "revenue: " + money(aggregate.total(rows)), "-- regions --"]
    for name, g in aggregate.group_by(rows, lambda r: r.region):
        out.append("%s: %d orders, revenue %s, avg %s" % (name, g.count, money(g.cents), money(aggregate.average(g))))
    out.append("-- months --")
    for name, g in aggregate.group_by(rows, lambda r: r.date[:7]):
        out.append("%s: %s" % (name, money(g.cents)))
    out.append("-- top products --")
    for rank, (name, cents) in enumerate(aggregate.top_products(rows, 3), 1):
        out.append("%d. %s %s" % (rank, name, money(cents)))
    return out
