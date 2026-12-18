package main

import (
	"fmt"
	"os"
	"strconv"
)

func solve(row, n int, cols []int) int {
	if row == n {
		return 1
	}
	count := 0
	for c := 0; c < n; c++ {
		safe := true
		for r := 0; r < row; r++ {
			d := cols[r] - c
			if d < 0 {
				d = -d
			}
			if cols[r] == c || d == row-r {
				safe = false
				break
			}
		}
		if safe {
			cols[row] = c
			count += solve(row+1, n, cols)
		}
	}
	return count
}

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	fmt.Println(solve(0, n, make([]int, n)))
}
