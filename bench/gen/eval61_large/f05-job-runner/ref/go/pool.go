package main

import "sync"

func runChunk(chunk []Job) []Outcome {
	out := make([]Outcome, 0, len(chunk))
	for _, j := range chunk {
		out = append(out, runJob(j))
	}
	return out
}

func runAll(js []Job, workers int) []Outcome {
	w := max(workers, 1)
	size := (len(js) + w - 1) / w
	parts := make([][]Outcome, w)
	var wg sync.WaitGroup
	for i := 0; i < w; i++ {
		lo := min(i*size, len(js))
		hi := min((i+1)*size, len(js))
		wg.Add(1)
		go func(i int, chunk []Job) {
			defer wg.Done()
			parts[i] = runChunk(chunk)
		}(i, js[lo:hi])
	}
	wg.Wait()
	var all []Outcome
	for _, part := range parts {
		all = append(all, part...)
	}
	return all
}
