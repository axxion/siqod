package main

import (
	"fmt"
	"os"
	"strconv"
	"strings"
)

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	out := []string{}
	for d := 2; d*d <= n; d++ {
		for n%d == 0 {
			out = append(out, strconv.Itoa(d))
			n /= d
		}
	}
	if n > 1 {
		out = append(out, strconv.Itoa(n))
	}
	fmt.Println(strings.Join(out, " "))
}
