package main

import (
	"crypto/sha256"
	"fmt"
	"os"
	"strconv"
)

// Products are wrapped in float64() so that a target with fused multiply-add (arm64) rounds each one, as Rust and Siqod do.
func main() {
	n, _ := strconv.Atoi(os.Args[1])
	bytes := make([]byte, 0, n*((n+7)/8))
	count := 0
	for y := 0; y < n; y++ {
		ci := 2*float64(y)/float64(n) - 1
		var bits uint8
		for x := 0; x < n; x++ {
			cr := 2*float64(x)/float64(n) - 1.5
			r, i := 0.0, 0.0
			var bit uint8 = 1
			for k := 0; k < 50; k++ {
				nr := float64(r*r) - float64(i*i) + cr
				ni := float64(2*r*i) + ci
				r, i = nr, ni
				if float64(r*r)+float64(i*i) > 4 {
					bit = 0
					break
				}
			}
			count += int(bit)
			bits = bits*2 + bit
			if x%8 == 7 {
				bytes = append(bytes, bits)
				bits = 0
			}
		}
		if n%8 != 0 {
			bytes = append(bytes, bits<<(8-n%8))
		}
	}
	fmt.Printf("%x\n%d\n", sha256.Sum256(bytes), count)
}
