package main

import (
	"fmt"
	"os"
	"sort"
	"strconv"
)

func main() {
	path := ""
	if len(os.Args) > 1 {
		path = os.Args[1]
	}
	data, err := os.ReadFile(path)
	if err != nil {
		fmt.Println("error: cannot read " + path)
		return
	}
	workers := 1
	if len(os.Args) > 2 {
		if n, err := strconv.Atoi(os.Args[2]); err == nil {
			workers = n
		}
	}
	results := runAll(parseJobs(string(data)), workers)
	sort.SliceStable(results, func(a, b int) bool { return results[a].ID < results[b].ID })
	failed := 0
	for _, r := range results {
		if r.Ok {
			fmt.Printf("%d ok %s\n", r.ID, r.Text)
		} else {
			failed++
			fmt.Printf("%d error %s\n", r.ID, r.Text)
		}
	}
	fmt.Printf("done: %d ok, %d failed\n", len(results)-failed, failed)
}
