package main

import (
	"fmt"
	"math"
	"os"
	"strconv"
)

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	var g [2][4]float64
	for i := 0; i < n; i++ {
		g[0][1] += 0.25
		g[1][2] += g[0][1] * 0.5
		g[1][3] += float64(i%4) * 0.5
	}
	fmt.Printf("%d %d %d\n", math.Float64bits(g[0][1]), math.Float64bits(g[1][2]), math.Float64bits(g[1][3]))
}
