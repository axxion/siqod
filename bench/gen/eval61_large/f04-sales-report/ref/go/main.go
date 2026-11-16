package main

import (
	"fmt"
	"os"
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
	rows, skipped := parseRows(string(data))
	for _, line := range report(rows, skipped) {
		fmt.Println(line)
	}
}
