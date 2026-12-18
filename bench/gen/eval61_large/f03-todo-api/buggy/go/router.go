package main

import (
	"encoding/json"
	"net/url"
	"strconv"
	"strings"
)

func dump(v any) string {
	data, _ := json.Marshal(v)
	return string(data)
}

func failure(status int, message string) (int, string) {
	return status, dump(map[string]string{"error": message})
}

func queryDone(query string) *bool {
	values, _ := url.ParseQuery(query)
	var v bool
	switch values.Get("done") {
	case "true":
		v = true
	case "false":
		return nil
	default:
		return nil
	}
	return &v
}

func parseBody(body string) map[string]any {
	var v any
	if err := json.Unmarshal([]byte(body), &v); err != nil {
		return nil
	}
	obj, _ := v.(map[string]any)
	return obj
}

func textOf(v map[string]any, key string) *string {
	if s, ok := v[key].(string); ok {
		return &s
	}
	return nil
}

func boolOf(v map[string]any, key string) *bool {
	if b, ok := v[key].(bool); ok {
		return &b
	}
	return nil
}

func create(store *Store, body string) (int, string) {
	v := parseBody(body)
	var title *string
	if v != nil {
		title = textOf(v, "title")
	}
	if title == nil || strings.TrimSpace(*title) == "" {
		return failure(400, "title required")
	}
	return 200, dump(store.add(*title))
}

func change(store *Store, id int, body string) (int, string) {
	if store.find(id) == nil {
		return failure(404, "not found")
	}
	v := parseBody(body)
	if v == nil {
		return failure(400, "bad json")
	}
	return 200, dump(store.update(id, textOf(v, "title"), boolOf(v, "done")))
}

func isDigits(s string) bool {
	if s == "" {
		return false
	}
	for i := 0; i < len(s); i++ {
		if s[i] < '0' || s[i] > '9' {
			return false
		}
	}
	return true
}

func byID(store *Store, method, idText, body string) (int, string) {
	if !isDigits(idText) {
		return failure(400, "bad id")
	}
	id, err := strconv.Atoi(idText)
	if err != nil {
		id = -1
	}
	switch method {
	case "GET":
		if t := store.find(id); t != nil {
			return 200, dump(t)
		}
		return failure(404, "not found")
	case "PATCH":
		return change(store, id, body)
	case "DELETE":
		if store.find(id) == nil {
			return failure(404, "not found")
		}
		store.remove(id)
		return 204, ""
	}
	return failure(405, "method not allowed")
}

func handle(store *Store, method, path, query, body string) (int, string) {
	parts := strings.Split(path, "/")
	if path == "/todos" {
		switch method {
		case "GET":
			return 200, dump(store.list(queryDone(query)))
		case "POST":
			return create(store, body)
		}
		return failure(405, "method not allowed")
	}
	if len(parts) == 3 && parts[1] == "todos" {
		return byID(store, method, parts[2], body)
	}
	return failure(404, "no route")
}
