use std::thread;

use crate::jobs::{self, Job, Outcome};

fn run_chunk(chunk: &[Job]) -> Vec<Outcome> {
    chunk.iter().map(jobs::run).collect()
}

pub fn run_all(js: &[Job], workers: i64) -> Vec<Outcome> {
    let w = workers.max(1) as usize;
    let size = (js.len() + w - 1) / w;
    let chunks: Vec<&[Job]> = (0..w)
        .map(|i| {
            let start = (i * size).min(js.len());
            let end = ((i + 1) * size).min(js.len());
            &js[start..end]
        })
        .filter(|c| !c.is_empty())
        .collect();
    thread::scope(|s| {
        let handles: Vec<_> = chunks.iter().map(|c| s.spawn(move || run_chunk(c))).collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap())
            .collect()
    })
}
