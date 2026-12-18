package main

import (
	"encoding/json"
	"fmt"
	"os"
	"strconv"
)

type Item struct {
	ID     int    `json:"id"`
	Name   string `json:"name"`
	Active bool   `json:"active"`
	Tags   []int  `json:"tags"`
}

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	items := make([]Item, 0, n)
	for i := 0; i < n; i++ {
		items = append(items, Item{i, "item" + strconv.Itoa(i), i%3 == 0, []int{i % 7, i % 11}})
	}
	text, err := json.Marshal(items)
	if err != nil {
		panic(err)
	}
	var v []any // the generic form, as json.Value and the Rust twin
	if err := json.Unmarshal(text, &v); err != nil {
		panic(err)
	}
	ids, tags, active := 0, 0, 0
	for _, it := range v {
		m := it.(map[string]any)
		ids += int(m["id"].(float64))
		for _, t := range m["tags"].([]any) {
			tags += int(t.(float64))
		}
		if m["active"].(bool) {
			active++
		}
	}
	fmt.Printf("%d %d %d %d\n", len(text), ids, tags, active)
}
