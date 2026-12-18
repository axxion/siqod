package main

import (
	"fmt"
	"os"
	"strconv"
	"strings"
)

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	rows := []string{}
	for i := 0; i < n; i++ {
		rows = append(rows, fmt.Sprintf("%d,%d,name%d", i, (i*7919)%100003, i%97))
	}
	text := strings.Join(rows, "\n")
	a, b, c := 0, 0, 0
	for _, line := range strings.Split(text, "\n") {
		f := strings.Split(line, ",")
		v, _ := strconv.Atoi(f[0])
		a += v
		v, _ = strconv.Atoi(f[1])
		b += v
		c += len(f[2])
	}
	fmt.Printf("%d %d %d %d\n", len(text), a, b, c)
}
