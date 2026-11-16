package main

import "fmt"

const fineCap = 2500

func lateDays(returned, due int) int {
	if returned >= due {
		return returned - due
	}
	return 0
}

func fine(kind string, days int) int {
	return min(days*rate(kind), fineCap)
}

func money(cents int) string {
	return fmt.Sprintf("%d.%02d", cents/100, cents%100)
}
