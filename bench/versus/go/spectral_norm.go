package main

import (
	"fmt"
	"math"
	"os"
	"strconv"
)

func entry(i, j int) float64 {
	return 1.0 / float64((i+j)*(i+j+1)/2+i+1)
}

// The product is wrapped in float64() so that a target with fused multiply-add (arm64) rounds it, as Rust and Siqod do.
func mul(x []float64, trans bool) []float64 {
	y := make([]float64, len(x))
	for i := range y {
		s := 0.0
		for j, v := range x {
			if trans {
				s += float64(v * entry(j, i))
			} else {
				s += float64(v * entry(i, j))
			}
		}
		y[i] = s
	}
	return y
}

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	u := make([]float64, n)
	for i := range u {
		u[i] = 1
	}
	v := make([]float64, n)
	for t := 0; t < 10; t++ {
		v = mul(mul(u, false), true)
		u = mul(mul(v, false), true)
	}
	uv, vv := 0.0, 0.0
	for i := range u {
		uv += float64(u[i] * v[i])
		vv += float64(v[i] * v[i])
	}
	fmt.Printf("%.9f\n", math.Sqrt(uv/vv))
}
