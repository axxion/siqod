package main

import (
	"fmt"
	"os"
	"strconv"
)

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	a := [][]int{}
	b := [][]int{}
	for i := 0; i < n; i++ {
		ra := []int{}
		rb := []int{}
		for j := 0; j < n; j++ {
			ra = append(ra, (i*17+j*3)%11)
			rb = append(rb, (i*5+j*7)%13)
		}
		a = append(a, ra)
		b = append(b, rb)
	}
	c := [][]int{}
	sum := 0
	for i := 0; i < n; i++ {
		row := []int{}
		for j := 0; j < n; j++ {
			s := 0
			for k := 0; k < n; k++ {
				s += a[i][k] * b[k][j]
			}
			row = append(row, s)
			sum += s
		}
		c = append(c, row)
	}
	fmt.Printf("%d %d %d\n", sum, c[0][0], c[n-1][n-1])
}
