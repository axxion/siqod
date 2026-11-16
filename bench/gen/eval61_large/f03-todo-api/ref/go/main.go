package main

import (
	"fmt"
	"io"
	"net/http"
	"os"
	"sync"
)

var (
	todos = newStore()
	lock  sync.Mutex
)

func serve(w http.ResponseWriter, r *http.Request) {
	raw, _ := io.ReadAll(r.Body)
	lock.Lock()
	status, text := handle(todos, r.Method, r.URL.Path, r.URL.RawQuery, string(raw))
	lock.Unlock()
	w.Header().Set("Content-Type", "application/json")
	if status == 204 {
		w.WriteHeader(status)
		return
	}
	data := []byte(text)
	w.Header().Set("Content-Length", fmt.Sprint(len(data)))
	w.WriteHeader(status)
	w.Write(data)
}

func main() {
	addr := "127.0.0.1:" + os.Args[1]
	if err := http.ListenAndServe(addr, http.HandlerFunc(serve)); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
}
