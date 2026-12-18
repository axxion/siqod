package main

import (
	"fmt"
	"os"
	"regexp"
	"strconv"
)

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	seed := 42
	seq := make([]byte, n)
	for i := range seq {
		seed = (seed*3877 + 29573) % 139968
		seq[i] = "acgt"[seed/34992]
	}
	for _, p := range []string{
		"agggtaaa|tttaccct",
		"[cgt]gggtaaa|tttaccc[acg]",
		"a[act]ggtaaa|tttacc[agt]t",
		"ag[act]gtaaa|tttac[agt]ct",
		"agg[act]taaa|ttta[agt]cct",
		"aggg[acg]aaa|ttt[cgt]ccct",
		"agggt[cgt]aa|tt[acg]accct",
		"agggta[cgt]a|t[acg]taccct",
		"agggtaa[cgt]|[acg]ttaccct",
	} {
		re := regexp.MustCompile(p)
		fmt.Printf("%s %d\n", p, len(re.FindAllIndex(seq, -1)))
	}
}
