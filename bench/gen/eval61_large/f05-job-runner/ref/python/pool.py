from concurrent.futures import ThreadPoolExecutor

import jobs


def run_chunk(chunk):
    return [jobs.run(j) for j in chunk]


def run_all(js, workers):
    w = max(workers, 1)
    size = (len(js) + w - 1) // w
    chunks = [js[i * size : (i + 1) * size] for i in range(w)]
    with ThreadPoolExecutor(max_workers=w) as ex:
        parts = list(ex.map(run_chunk, chunks))
    return [o for part in parts for o in part]
