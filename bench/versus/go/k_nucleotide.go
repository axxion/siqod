package main

import (
	"fmt"
	"os"
	"strconv"
)

func dna(n int, seed *int) []byte {
	out := make([]byte, n)
	for i := range out {
		*seed = (*seed*3877 + 29573) % 139968
		out[i] = "ACGT"[*seed/34992]
	}
	return out
}

func main() {
	left, _ := strconv.Atoi(os.Args[1])
	state := 42
	last := -1
	var freq [20]int
	for left > 0 {
		size := left
		if size > 100000 {
			size = 100000
		}
		for _, c := range dna(size, &state) {
			var k int
			switch c {
			case 'A':
				k = 0
			case 'C':
				k = 1
			case 'G':
				k = 2
			default:
				k = 3
			}
			freq[k]++
			if last >= 0 {
				freq[4+last*4+k]++
			}
			last = k
		}
		left -= size
	}
	bases := []string{"A", "C", "G", "T"}
	for i, a := range bases {
		fmt.Printf("%s %d\n", a, freq[i])
	}
	for i, a := range bases {
		for j, b := range bases {
			fmt.Printf("%s%s %d\n", a, b, freq[4+4*i+j])
		}
	}
}
