package main

import (
	"fmt"
	"os"
)

func main() {
	s := ""
	if len(os.Args) > 1 {
		s = os.Args[1]
	}
	match := map[rune]rune{')': '(', ']': '[', '}': '{'}
	stack := []rune{}
	ok := true
	for _, c := range s {
		switch c {
		case '(', '[', '{':
			stack = append(stack, c)
		case ')', ']', '}':
			if len(stack) == 0 || stack[len(stack)-1] != match[c] {
				ok = false
			} else {
				stack = stack[:len(stack)-1]
			}
		}
		if !ok {
			break
		}
	}
	fmt.Println(ok && len(stack) == 0)
}
