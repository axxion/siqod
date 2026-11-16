use std::thread;
use std::time::Duration;

pub struct Job {
    pub id: i64,
    pub kind: String,
    pub args: Vec<String>,
}

pub struct Outcome {
    pub id: i64,
    pub ok: bool,
    pub text: String,
}

pub fn parse(text: &str) -> Vec<Job> {
    let mut out = Vec::new();
    for line in text.split('\n') {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() >= 2 && !f[0].starts_with('#') {
            if let Ok(id) = f[0].parse::<i64>() {
                out.push(Job {
                    id,
                    kind: f[1].to_string(),
                    args: f[2..].iter().map(|s| s.to_string()).collect(),
                });
            }
        }
    }
    out
}

fn fib(n: i128) -> i128 {
    let (mut a, mut b) = (0, 1);
    for _ in 0..n {
        let t = a + b;
        a = b;
        b = t;
    }
    a
}

fn to_int(args: &[String]) -> Option<i128> {
    if args.len() != 1 {
        return None;
    }
    args[0].parse().ok()
}

pub fn run(j: &Job) -> Outcome {
    let n = to_int(&j.args);
    let outcome = |ok: bool, text: String| Outcome { id: j.id, ok, text };
    if j.kind == "upper" {
        return outcome(true, j.args.join(" ").to_uppercase());
    }
    if j.kind == "fail" {
        return outcome(false, j.args.join(" "));
    }
    if !matches!(j.kind.as_str(), "sleep" | "sum" | "fib") {
        return outcome(false, format!("unknown job kind {}", j.kind));
    }
    let n = match n {
        Some(n) if !(j.kind == "fib" && !(0..=90).contains(&n)) => n,
        _ => return outcome(false, "bad argument".to_string()),
    };
    if j.kind == "sleep" {
        thread::sleep(Duration::from_millis(n.max(0) as u64));
        return outcome(true, format!("slept {}", n));
    }
    if j.kind == "sum" {
        return outcome(true, (1..=n).sum::<i128>().to_string());
    }
    outcome(true, fib(n).to_string())
}
