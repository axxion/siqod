package main

import (
	"fmt"
	"os"
	"sort"
	"strings"
)

type memberFine struct {
	member string
	cents  int
}

func report(items map[string]Item, events string) {
	ledger := newLedger()
	for i, line := range strings.Split(events, "\n") {
		if strings.TrimSpace(line) != "" {
			ledger.apply(items, i+1, line)
		}
	}
	fmt.Println("-- errors --")
	for _, e := range ledger.Errors {
		fmt.Println(e)
	}
	fmt.Println("-- on loan --")
	held := make([]Loan, 0, len(ledger.OnLoan))
	for _, loan := range ledger.OnLoan {
		held = append(held, loan)
	}
	sort.Slice(held, func(a, b int) bool {
		if held[a].Due != held[b].Due {
			return held[a].Due > held[b].Due
		}
		return held[a].Item < held[b].Item
	})
	for _, x := range held {
		fmt.Printf("%s %s %s due %s\n", x.Item, items[x.Item].Title, x.Member, dateOf(x.Due))
	}
	fmt.Println("-- fines --")
	var owed []memberFine
	for m, c := range ledger.Fines {
		if c > 0 {
			owed = append(owed, memberFine{m, c})
		}
	}
	sort.Slice(owed, func(a, b int) bool {
		if owed[a].cents != owed[b].cents {
			return owed[a].cents > owed[b].cents
		}
		return owed[a].member < owed[b].member
	})
	for _, e := range owed {
		fmt.Printf("%s %s\n", e.member, money(e.cents))
	}
	fmt.Println("-- totals --")
	fmt.Printf("checkouts %d\n", ledger.Checkouts)
	fmt.Printf("returns %d\n", ledger.Returns)
	fmt.Printf("late %d\n", ledger.Late)
}

func main() {
	if len(os.Args) < 3 {
		fmt.Println("error: cannot read input")
		return
	}
	c, err1 := os.ReadFile(os.Args[1])
	e, err2 := os.ReadFile(os.Args[2])
	if err1 != nil || err2 != nil {
		fmt.Println("error: cannot read input")
		return
	}
	report(parseCatalog(string(c)), string(e))
}
