package main

import (
	"fmt"
	"os"
	"strconv"
)

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	m := map[string]int{}
	for i := 0; i < n; i++ {
		m["key"+strconv.Itoa(i)] = i
	}
	sum, miss := 0, 0
	for i := 0; i < n; i++ {
		k := (i * 7919) % n
		sum += m["key"+strconv.Itoa(k)]
		if _, ok := m["miss"+strconv.Itoa(i)]; ok {
			miss++
		}
	}
	fmt.Printf("%d %d %d\n", len(m), sum, miss)
}
