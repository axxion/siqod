package main

import (
	"fmt"
	"os"
	"strings"
)

func main() {
	args := os.Args[1:]
	out := make([]string, 0, len(args))
	for i := len(args) - 1; i >= 0; i-- {
		out = append(out, args[i])
	}
	fmt.Println(strings.Join(out, " "))
}
