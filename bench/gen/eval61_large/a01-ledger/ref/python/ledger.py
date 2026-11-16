class Ledger:
    def __init__(self):
        self.accounts = {}

    def check(self, name, amount):
        if name not in self.accounts:
            raise ValueError("no such account")
        if amount <= 0:
            raise ValueError("bad amount")

    def apply(self, cmd):
        acc = self.accounts
        if cmd.op == "open":
            if cmd.names[0] in acc:
                raise ValueError("account exists")
            acc[cmd.names[0]] = cmd.amount
        elif cmd.op == "deposit":
            self.check(cmd.names[0], cmd.amount)
            acc[cmd.names[0]] += cmd.amount
        elif cmd.op == "withdraw":
            self.check(cmd.names[0], cmd.amount)
            if acc[cmd.names[0]] < cmd.amount:
                raise ValueError("insufficient funds")
            acc[cmd.names[0]] -= cmd.amount
        elif cmd.op == "transfer":
            a, b = cmd.names
            self.check(a, 1)
            self.check(b, cmd.amount)
            if a == b:
                raise ValueError("same account")
            if acc[a] < cmd.amount:
                raise ValueError("insufficient funds")
            acc[a] -= cmd.amount
            acc[b] += cmd.amount
        else:
            n = cmd.names[0]
            if n not in acc:
                raise ValueError("no such account")
            if acc[n] != 0:
                raise ValueError("balance not zero")
            del acc[n]

    def total(self):
        return sum(self.accounts.values())
