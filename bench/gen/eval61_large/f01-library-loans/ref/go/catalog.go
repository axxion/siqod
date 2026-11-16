package main

import "strings"

var periods = map[string]int{"book": 21, "dvd": 7, "magazine": 7}
var rates = map[string]int{"book": 10, "dvd": 100, "magazine": 5}

type Item struct {
	ID    string
	Title string
	Kind  string
}

func parseCatalog(text string) map[string]Item {
	items := map[string]Item{}
	for _, line := range strings.Split(text, "\n") {
		parts := strings.Split(strings.TrimSpace(line), "|")
		if len(parts) == 3 {
			kind := strings.TrimSpace(parts[2])
			if _, ok := periods[kind]; ok {
				id := strings.TrimSpace(parts[0])
				items[id] = Item{id, strings.TrimSpace(parts[1]), kind}
			}
		}
	}
	return items
}

func period(kind string) int {
	return periods[kind]
}

func rate(kind string) int {
	return rates[kind]
}
