package main

import (
	"fmt"
	"os"
	"strings"
)

func calc(line string) (int, error) {
	ts, err := lex(line)
	if err != nil {
		return 0, err
	}
	tree, err := parse(ts)
	if err != nil {
		return 0, err
	}
	return evaluate(tree)
}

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
	for _, line := range strings.Split(string(data), "\n") {
		line = strings.TrimSpace(line)
		if line != "" && !strings.HasPrefix(line, "#") {
			v, err := calc(line)
			if err != nil {
				fmt.Println("error: " + err.Error())
			} else {
				fmt.Println(v)
			}
		}
	}
}
