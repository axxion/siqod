// g12_file_io.rs: Write 64 MiB to a temp file, read it back, checksum, delete
fn main() {
    let div: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let path = std::env::args().nth(2).unwrap_or_else(|| "tmp_io_bench_rs.bin".to_string());
    let n = (64 * 1024 * 1024) / div;
    let mut b = vec![0u8; n];
    for i in 0..n {
        b[i] = ((i * 31 + 17) & 255) as u8;
    }
    std::fs::write(&path, &b).unwrap();
    let read_back = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    let mut h: i64 = 0;
    let mut i = 0;
    while i < read_back.len() {
        h = (h * 131 + read_back[i] as i64) % 1000000007;
        i += 64;
    }
    println!("{} {}", read_back.len(), h);
}
