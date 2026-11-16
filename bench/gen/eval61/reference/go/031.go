package main

import (
	"fmt"
	"os"
	"sort"
	"strconv"
	"strings"
)

func main() {
	nums := []int{}
	for _, a := range os.Args[1:] {
		n, _ := strconv.Atoi(a)
		nums = append(nums, n)
	}
	sort.Ints(nums)
	parts := make([]string, len(nums))
	for i, n := range nums {
		parts[i] = strconv.Itoa(n)
	}
	fmt.Println(strings.Join(parts, " "))
}
