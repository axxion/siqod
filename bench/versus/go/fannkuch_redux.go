package main

import (
	"fmt"
	"os"
	"strconv"
)

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	p := make([]int, n)
	c := make([]int, n)
	for i := range p {
		p[i] = i
		c[i] = i
	}
	q := make([]int, n)
	sign, total, best := 1, 0, 0
	for {
		copy(q, p)
		f := 0
		for q[0] > 0 {
			end := q[0]
			for i, j := 0, end; i < j; i, j = i+1, j-1 {
				q[i], q[j] = q[j], q[i]
			}
			f++
		}
		total += sign * f
		if f > best {
			best = f
		}
		sign = -sign
		k := 1
		for k < n {
			x := p[0]
			copy(p[:k], p[1:k+1])
			p[k] = x
			if c[k] > 0 {
				c[k]--
				break
			}
			c[k] = k
			k++
		}
		if k == n {
			break
		}
	}
	fmt.Printf("%d\n%d\n", total, best)
}
