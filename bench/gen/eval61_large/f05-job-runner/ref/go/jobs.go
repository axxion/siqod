package main

import (
	"strconv"
	"strings"
	"time"
)

type Job struct {
	ID   int
	Kind string
	Args []string
}

type Outcome struct {
	ID   int
	Ok   bool
	Text string
}

func parseJobs(text string) []Job {
	var out []Job
	for _, line := range strings.Split(text, "\n") {
		f := strings.Fields(line)
		if len(f) >= 2 && !strings.HasPrefix(f[0], "#") {
			id, err := strconv.Atoi(f[0])
			if err == nil {
				out = append(out, Job{id, f[1], f[2:]})
			}
		}
	}
	return out
}

func fib(n int) int {
	a, b := 0, 1
	for i := 0; i < n; i++ {
		a, b = b, a+b
	}
	return a
}

func toInt(args []string) (int, bool) {
	if len(args) != 1 {
		return 0, false
	}
	n, err := strconv.Atoi(args[0])
	return n, err == nil
}

func runJob(j Job) Outcome {
	n, ok := toInt(j.Args)
	if j.Kind == "upper" {
		return Outcome{j.ID, true, strings.ToUpper(strings.Join(j.Args, " "))}
	}
	if j.Kind == "fail" {
		return Outcome{j.ID, false, strings.Join(j.Args, " ")}
	}
	if j.Kind != "sleep" && j.Kind != "sum" && j.Kind != "fib" {
		return Outcome{j.ID, false, "unknown job kind " + j.Kind}
	}
	if !ok || (j.Kind == "fib" && (n < 0 || n > 90)) {
		return Outcome{j.ID, false, "bad argument"}
	}
	if j.Kind == "sleep" {
		time.Sleep(time.Duration(n) * time.Millisecond)
		return Outcome{j.ID, true, "slept " + strconv.Itoa(n)}
	}
	if j.Kind == "sum" {
		total := 0
		for i := 1; i <= n; i++ {
			total += i
		}
		return Outcome{j.ID, true, strconv.Itoa(total)}
	}
	return Outcome{j.ID, true, strconv.Itoa(fib(n))}
}
