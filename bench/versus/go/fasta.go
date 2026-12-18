package main

import (
	"bufio"
	"os"
	"strconv"
)

func record(n int, letters string, p []float64, seed *int) []byte {
	limits := make([]float64, 0, len(p))
	sum := 0.0
	for _, w := range p {
		sum += w
		limits = append(limits, sum)
	}
	out := make([]byte, 0, n+n/60+1)
	for i := 0; i < n; i++ {
		k := i % len(letters)
		if len(limits) > 0 {
			*seed = (*seed*3877 + 29573) % 139968
			f := float64(*seed) / 139968.0
			k = 0
			for f >= limits[k] {
				k++
			}
		}
		out = append(out, letters[k])
		if (i%60 == 59 || i+1 == n) && i+1 < n {
			out = append(out, '\n')
		}
	}
	return out
}

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	seed := 42
	one := record(n/5, "GGCCGGGCGCGGTGGCTCACGCCTGTAATCCCAGCACTTTGGGAGGCCGAGGCGGGCGGATCACCTGAGGTCAGGAGTTCGAGACCAGCCTGGCCAACATGGTGAAACCCCGTCTCTACTAAAAATACAAAAATTAGCCGGGCGTGGTGGCGCGCGCCTGTAATCCCAGCTACTCGGGAGGCTGAGGCAGGAGAATCGCTTGAACCCGGGAGGCGGAGGTTGCAGTGAGCCGAGATCGCGCCACTGCACTCCAGCCTGGGCGACAGAGCGAGACTCCGTCTCAAAAA", nil, &seed)
	two := record(n*3/10, "acgtBDHKMNRSVWY", []float64{0.27, 0.12, 0.12, 0.27, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02, 0.02}, &seed)
	three := record(n-n/5-n*3/10, "acgt", []float64{0.302954942668, 0.1979883004921, 0.1975473066391, 0.3015094502008}, &seed)
	w := bufio.NewWriterSize(os.Stdout, 1<<20)
	w.WriteString(">ONE Homo sapiens alu\n")
	w.Write(one)
	w.WriteString("\n>TWO IUB ambiguity codes\n")
	w.Write(two)
	w.WriteString("\n>THREE Homo sapiens frequency\n")
	w.Write(three)
	w.WriteString("\n")
	w.Flush()
}
