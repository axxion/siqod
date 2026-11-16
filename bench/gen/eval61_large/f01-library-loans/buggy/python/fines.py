import catalog

CAP = 2500


def late_days(returned, due):
    return returned - due if returned >= due else 0


def fine(kind, days):
    return min(days * catalog.rate(kind), CAP)


def money(cents):
    return "%d.%02d" % (cents // 100, cents % 100)
