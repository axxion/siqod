package main

import (
	"fmt"
	"math"
	"os"
	"strconv"
)

func bump(xs []float64, k int) {
	xs[k%4] += 0.25
}

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	var g [2][4]float64
	for i := 0; i < n; i++ {
		bump(g[1][:], i)
	}
	fmt.Printf("%d %d %d %d\n", math.Float64bits(g[1][0]), math.Float64bits(g[1][1]), math.Float64bits(g[1][2]), math.Float64bits(g[1][3]))
}
