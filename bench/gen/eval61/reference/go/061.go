package main

import (
	"fmt"
	"os"
	"strconv"
)

func main() {
	st := []int{}
	for _, a := range os.Args[1:] {
		switch a {
		case "+", "-", "*", "/":
			b, x := st[len(st)-1], st[len(st)-2]
			st = st[:len(st)-2]
			switch a {
			case "+":
				st = append(st, x+b)
			case "-":
				st = append(st, x-b)
			case "*":
				st = append(st, x*b)
			default:
				st = append(st, x/b)
			}
		default:
			n, _ := strconv.Atoi(a)
			st = append(st, n)
		}
	}
	fmt.Println(st[len(st)-1])
}
