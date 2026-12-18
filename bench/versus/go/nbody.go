package main

import (
	"fmt"
	"math"
	"os"
	"strconv"
)

// Products are wrapped in float64() so that a target with fused multiply-add (arm64) rounds each one, as Rust and Siqod do.
func energy(b *[5][7]float64) float64 {
	e := 0.0
	for i := 0; i < 5; i++ {
		p := &b[i]
		for k := 3; k < 6; k++ {
			e += float64(0.5 * p[6] * p[k] * p[k])
		}
		for j := i + 1; j < 5; j++ {
			q := &b[j]
			r := 0.0
			for k := 0; k < 3; k++ {
				d := p[k] - q[k]
				r += float64(d * d)
			}
			e -= p[6] * q[6] / math.Sqrt(r)
		}
	}
	return e
}

func main() {
	b := [5][7]float64{
		{0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0},
		{4.841431442464721, -1.1603200440274284, -0.10362204447112311, 0.001660076642744037, 0.007699011184197404, -0.0000690460016972063, 0.0009547919384243266},
		{8.34336671824458, 4.124798564124305, -0.4035234171143214, -0.002767425107268624, 0.004998528012349172, 0.00002304172975737639, 0.0002858859806661308},
		{12.894369562139131, -15.111151401698631, -0.22330757889265573, 0.002964601375647616, 0.0023784717395948095, -0.000029658956854023756, 0.00004366244043351563},
		{15.379697114850917, -25.919314609987964, 0.17925877295037118, 0.0026806777249038932, 0.001628241700382423, -0.00009515922545197159, 0.000051513890204661145},
	}
	var pi float64 = math.Pi // a variable: the constant product 4*Pi*Pi would be exact in Go
	four := 4.0
	for i := 0; i < 5; i++ {
		b[i][6] *= four * pi * pi
		for k := 3; k < 6; k++ {
			b[i][k] *= 365.24
			if i > 0 {
				b[0][k] -= b[i][k] * b[i][6] / b[0][6]
			}
		}
	}
	fmt.Printf("%.9f\n", energy(&b))
	steps, _ := strconv.Atoi(os.Args[1])
	for t := 0; t < steps; t++ {
		for i := 0; i < 5; i++ {
			for j := i + 1; j < 5; j++ {
				r := 0.0
				for k := 0; k < 3; k++ {
					d := b[i][k] - b[j][k]
					r += float64(d * d)
				}
				f := 0.01 / float64(r*math.Sqrt(r))
				for k := 0; k < 3; k++ {
					a := (b[i][k] - b[j][k]) * f
					b[i][k+3] -= float64(a * b[j][6])
					b[j][k+3] += float64(a * b[i][6])
				}
			}
		}
		for i := 0; i < 5; i++ {
			for k := 0; k < 3; k++ {
				b[i][k] += float64(0.01 * b[i][k+3])
			}
		}
	}
	fmt.Printf("%.9f\n", energy(&b))
}
