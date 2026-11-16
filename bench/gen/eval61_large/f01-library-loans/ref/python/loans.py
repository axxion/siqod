from dataclasses import dataclass, field
from datetime import date

import catalog
import fines

MAX_LOANS = 3


@dataclass
class Loan:
    item: str
    member: str
    due: int


@dataclass
class Ledger:
    on_loan: dict = field(default_factory=dict)
    fines: dict = field(default_factory=dict)
    errors: list = field(default_factory=list)
    checkouts: int = 0
    returns: int = 0
    late: int = 0

    def count_of(self, member):
        return sum(1 for loan in self.on_loan.values() if loan.member == member)

    def apply(self, items, no, line):
        f = line.split()
        day = day_of(f[0]) if len(f) == 4 else None
        if day is None or f[1] not in ("CHECKOUT", "RETURN"):
            self.errors.append("%d: malformed event" % no)
            return
        member, id = f[2], f[3]
        if id not in items:
            self.errors.append("%d: unknown item" % no)
            return
        item = items[id]
        if f[1] == "CHECKOUT":
            if id in self.on_loan:
                self.errors.append("%d: already on loan" % no)
            elif self.count_of(member) >= MAX_LOANS:
                self.errors.append("%d: limit reached" % no)
            else:
                self.on_loan[id] = Loan(id, member, day + catalog.period(item.kind))
                self.checkouts += 1
        else:
            loan = self.on_loan.get(id)
            if loan is None:
                self.errors.append("%d: not on loan" % no)
            elif loan.member != member:
                self.errors.append("%d: wrong member" % no)
            else:
                del self.on_loan[id]
                self.returns += 1
                days = fines.late_days(day, loan.due)
                if days > 0:
                    self.late += 1
                    self.fines[member] = self.fines.get(member, 0) + fines.fine(item.kind, days)


def day_of(text):
    try:
        return date.fromisoformat(text).toordinal()
    except ValueError:
        return None
