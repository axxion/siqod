package main

import (
	"fmt"
	"os"
	"strconv"
)

type Tree struct{ l, r *Tree }

func build(d int) *Tree {
	if d == 0 {
		return &Tree{}
	}
	return &Tree{build(d - 1), build(d - 1)}
}

func check(t *Tree) int {
	if t.l == nil {
		return 1
	}
	return 1 + check(t.l) + check(t.r)
}

func main() {
	m, _ := strconv.Atoi(os.Args[1])
	if m < 6 {
		m = 6
	}
	fmt.Printf("stretch tree of depth %d check: %d\n", m+1, check(build(m+1)))
	long := build(m)
	for d := 4; d <= m; d += 2 {
		count := 1 << (m - d + 4)
		sum := 0
		for i := 0; i < count; i++ {
			sum += check(build(d))
		}
		fmt.Printf("%d trees of depth %d check: %d\n", count, d, sum)
	}
	fmt.Printf("long lived tree of depth %d check: %d\n", m, check(long))
}
