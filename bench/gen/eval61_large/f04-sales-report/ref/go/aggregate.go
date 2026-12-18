package main

import "sort"

type Group struct {
	Name  string
	Count int
	Cents int
}

func total(rows []Row) int {
	sum := 0
	for _, r := range rows {
		sum += r.Qty * r.Cents
	}
	return sum
}

func groupBy(rows []Row, key func(Row) string) []Group {
	index := map[string]*Group{}
	for _, r := range rows {
		k := key(r)
		g, ok := index[k]
		if !ok {
			g = &Group{Name: k}
			index[k] = g
		}
		g.Count++
		g.Cents += r.Qty * r.Cents
	}
	groups := make([]Group, 0, len(index))
	for _, g := range index {
		groups = append(groups, *g)
	}
	sort.Slice(groups, func(a, b int) bool { return groups[a].Name < groups[b].Name })
	return groups
}

func average(g Group) int {
	return (2*g.Cents + g.Count) / (2 * g.Count)
}

func topProducts(rows []Row, n int) []Group {
	products := groupBy(rows, func(r Row) string { return r.Product })
	sort.Slice(products, func(a, b int) bool {
		if products[a].Cents != products[b].Cents {
			return products[a].Cents > products[b].Cents
		}
		return products[a].Name < products[b].Name
	})
	if len(products) > n {
		products = products[:n]
	}
	return products
}
