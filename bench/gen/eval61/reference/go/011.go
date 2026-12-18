package main

import (
	"fmt"
	"os"
	"strconv"
)

func main() {
	k, _ := strconv.Atoi(os.Args[1])
	out := []rune{}
	for _, c := range os.Args[2] {
		if c >= 'a' && c <= 'z' {
			c = 'a' + (c-'a'+rune(k))%26
		}
		out = append(out, c)
	}
	fmt.Println(string(out))
}
