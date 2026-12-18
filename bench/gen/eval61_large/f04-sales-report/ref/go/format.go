package main

import "fmt"

func money(cents int) string {
	return fmt.Sprintf("%d.%02d", cents/100, cents%100)
}

func report(rows []Row, skipped int) []string {
	out := []string{
		fmt.Sprintf("rows: %d (skipped %d)", len(rows), skipped),
		"revenue: " + money(total(rows)),
		"-- regions --",
	}
	for _, g := range groupBy(rows, func(r Row) string { return r.Region }) {
		out = append(out, fmt.Sprintf("%s: %d orders, revenue %s, avg %s", g.Name, g.Count, money(g.Cents), money(average(g))))
	}
	out = append(out, "-- months --")
	for _, g := range groupBy(rows, func(r Row) string { return string([]rune(r.Date)[:7]) }) {
		out = append(out, fmt.Sprintf("%s: %s", g.Name, money(g.Cents)))
	}
	out = append(out, "-- top products --")
	for i, g := range topProducts(rows, 3) {
		out = append(out, fmt.Sprintf("%d. %s %s", i+1, g.Name, money(g.Cents)))
	}
	return out
}
