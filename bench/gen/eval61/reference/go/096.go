package main

import (
	"fmt"
	"os"
	"sort"
	"strings"
)

func permute(chars []rune, used []bool, cur []rune, out *[]string) {
	if len(cur) == len(chars) {
		*out = append(*out, string(cur))
		return
	}
	for i := range chars {
		if !used[i] {
			used[i] = true
			permute(chars, used, append(cur, chars[i]), out)
			used[i] = false
		}
	}
}

func main() {
	chars := []rune(os.Args[1])
	out := []string{}
	permute(chars, make([]bool, len(chars)), nil, &out)
	sort.Strings(out)
	fmt.Println(strings.Join(out, " "))
}
