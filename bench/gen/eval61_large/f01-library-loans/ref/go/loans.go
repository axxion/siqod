package main

import (
	"fmt"
	"strings"
	"time"
)

const maxLoans = 3

type Loan struct {
	Item   string
	Member string
	Due    int
}

type Ledger struct {
	OnLoan    map[string]Loan
	Fines     map[string]int
	Errors    []string
	Checkouts int
	Returns   int
	Late      int
}

func newLedger() *Ledger {
	return &Ledger{OnLoan: map[string]Loan{}, Fines: map[string]int{}}
}

func (l *Ledger) countOf(member string) int {
	n := 0
	for _, loan := range l.OnLoan {
		if loan.Member == member {
			n++
		}
	}
	return n
}

func (l *Ledger) fail(no int, msg string) {
	l.Errors = append(l.Errors, fmt.Sprintf("%d: %s", no, msg))
}

func (l *Ledger) apply(items map[string]Item, no int, line string) {
	f := strings.Fields(line)
	day, ok := 0, false
	if len(f) == 4 {
		day, ok = dayOf(f[0])
	}
	if !ok || (f[1] != "CHECKOUT" && f[1] != "RETURN") {
		l.fail(no, "malformed event")
		return
	}
	member, id := f[2], f[3]
	item, known := items[id]
	if !known {
		l.fail(no, "unknown item")
		return
	}
	if f[1] == "CHECKOUT" {
		if _, taken := l.OnLoan[id]; taken {
			l.fail(no, "already on loan")
		} else if l.countOf(member) >= maxLoans {
			l.fail(no, "limit reached")
		} else {
			l.OnLoan[id] = Loan{id, member, day + period(item.Kind)}
			l.Checkouts++
		}
	} else {
		loan, held := l.OnLoan[id]
		if !held {
			l.fail(no, "not on loan")
		} else if loan.Member != member {
			l.fail(no, "wrong member")
		} else {
			delete(l.OnLoan, id)
			l.Returns++
			days := lateDays(day, loan.Due)
			if days > 0 {
				l.Late++
				l.Fines[member] += fine(item.Kind, days)
			}
		}
	}
}

func dayOf(text string) (int, bool) {
	if len(text) != 10 {
		return 0, false
	}
	t, err := time.Parse("2006-01-02", text)
	if err != nil {
		return 0, false
	}
	return int(t.Unix() / 86400), true
}

func dateOf(day int) string {
	return time.Unix(int64(day)*86400, 0).UTC().Format("2006-01-02")
}
