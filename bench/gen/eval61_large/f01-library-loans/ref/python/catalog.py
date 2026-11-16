from dataclasses import dataclass

PERIODS = {"book": 21, "dvd": 7, "magazine": 7}
RATES = {"book": 10, "dvd": 100, "magazine": 5}


@dataclass
class Item:
    id: str
    title: str
    kind: str


def parse(text):
    items = {}
    for line in text.split("\n"):
        parts = line.strip().split("|")
        if len(parts) == 3 and parts[2].strip() in PERIODS:
            items[parts[0].strip()] = Item(parts[0].strip(), parts[1].strip(), parts[2].strip())
    return items


def period(kind):
    return PERIODS.get(kind, 0)


def rate(kind):
    return RATES.get(kind, 0)
