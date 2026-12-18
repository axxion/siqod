package main

import (
	"fmt"
	"math/big"
	"os"
	"strconv"
)

func atanInv(scale *big.Int, x int64) *big.Int {
	bx := big.NewInt(x)
	bxx := big.NewInt(x * x)
	term := new(big.Int).Quo(scale, bx)
	total := new(big.Int)
	part := new(big.Int)
	k := int64(1)
	for term.Sign() > 0 {
		part.Quo(term, big.NewInt(k))
		if k%4 == 1 {
			total.Add(total, part)
		} else {
			total.Sub(total, part)
		}
		term.Quo(term, bxx)
		k += 2
	}
	return total
}

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	scale := new(big.Int).Exp(big.NewInt(10), big.NewInt(int64(n+15)), nil)
	a := atanInv(scale, 5)
	a.Mul(a, big.NewInt(16))
	b := atanInv(scale, 239)
	b.Mul(b, big.NewInt(4))
	a.Sub(a, b)
	fmt.Println(a.String()[:n])
}
