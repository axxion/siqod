package main

import (
	"fmt"
	"os"
	"slices"
	"strconv"
)

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	x := 12345
	xs := []int{}
	for i := 0; i < n; i++ {
		x = (x*1103515245 + 12345) % 2147483648
		xs = append(xs, x)
	}
	slices.Sort(xs)
	h := 0
	for _, v := range xs {
		h = (h*31 + v) % 1000000007
	}
	fmt.Printf("%d %d %d %d\n", xs[0], xs[n/2], xs[n-1], h)
}
