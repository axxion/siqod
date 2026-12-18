package main

import (
	"fmt"
	"os"
	"strconv"
)

func main() {
	sum := 0
	for _, a := range os.Args[1:] {
		n, _ := strconv.Atoi(a)
		sum += n
	}
	fmt.Println(sum)
}
