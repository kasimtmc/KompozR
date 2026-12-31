//! (tests) The inputs the reference files of `tests/fixtures/zstd` and `tests/fixtures/xz` were made of, made again
//! the way `tests/fixtures/make-compressed.py` makes them, and the system's tools where they are installed.

use std::path::{Path, PathBuf};

const WORDS: [&str; 22] = [
    "the", "archive", "kompoz", "folder", "entry", "zstd", "frame", "block", "match", "literal", "offset", "window",
    "huffman", "state", "table", "of", "and", "a", "to", "is", "in", "stream",
];

fn step(x: u64) -> u64 {
    x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407)
}

/// Words and numbers, `n` bytes of them: text that compresses well.
pub fn corpus(n: usize, seed: u64) -> Vec<u8> {
    let (mut x, mut out, mut k) = (seed, Vec::with_capacity(n + 16), 0);
    while out.len() < n {
        x = step(x);
        let r = x >> 33;
        if r % 17 == 0 {
            out.extend_from_slice((r % 100_000).to_string().as_bytes());
        } else {
            out.extend_from_slice(WORDS[(r % WORDS.len() as u64) as usize].as_bytes());
        }
        k += 1;
        out.push(if k % 12 == 0 { b'\n' } else { b' ' });
    }
    out.truncate(n);
    out
}

/// `n` bytes that don't compress.
pub fn noise(n: usize, seed: u64) -> Vec<u8> {
    let mut x = seed;
    (0..n)
        .map(|_| {
            x = step(x);
            (x >> 56) as u8
        })
        .collect()
}

/// The input named `name` (the fixtures' file names' first part).
pub fn input(name: &str) -> Vec<u8> {
    match name {
        "text" => corpus(150_000, 1),
        "noise" => noise(20_000, 2),
        "short" => corpus(20_000, 7),
        "zeros" => vec![0; 150_000],
        "mixed" => [corpus(60_000, 3), noise(10_000, 4), vec![0; 40_000], corpus(60_000, 5)].concat(),
        "small" => b"hello, zstd\n".to_vec(),
        "empty" => Vec::new(),
        _ => panic!("no input {name}"),
    }
}

pub fn fixture(path: &str) -> Vec<u8> {
    let at = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(path);
    std::fs::read(&at).unwrap_or_else(|e| panic!("{}: {e}", at.display()))
}

/// The system's `tool` where it is installed (the tests that need it say so and pass otherwise).
pub fn tool(tool: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|p| p.join(tool)).find(|p| p.is_file())
}

/// `input` through `tool args` (its standard input and output).
pub fn run(tool: &Path, args: &[&str], input: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut child = std::process::Command::new(tool)
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let data = input.to_vec();
    let writer = std::thread::spawn(move || stdin.write_all(&data));
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap().unwrap();
    assert!(out.status.success(), "{} {args:?} failed", tool.display());
    out.stdout
}
