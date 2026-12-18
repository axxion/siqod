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

func rc(s []byte) []byte {
	out := make([]byte, len(s))
	for i := range s {
		var c byte
		switch s[len(s)-1-i] {
		case 'A':
			c = 'T'
		case 'T':
			c = 'A'
		case 'C':
			c = 'G'
		default:
			c = 'C'
		}
		out[i] = c
	}
	return out
}

func main() {
	remaining, _ := strconv.Atoi(os.Args[1])
	seed := 42
	var checksum uint64
	for remaining > 0 {
		n := remaining
		if n > 100000 {
			n = 100000
		}
		for _, c := range rc(dna(n, &seed)) {
			checksum = (checksum*31 + uint64(c)) % 1000000007
		}
		remaining -= n
	}
	fmt.Println(checksum)
}
