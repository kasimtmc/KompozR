//! `kompoz-lsp`: KompozR's language server on stdin/stdout (see the library's doc), or `--kate` to install Kate's
//! support.
//!
//! ```text
//! kompoz-lsp [--lsp] [--rust-analyzer PATH | --no-rust-analyzer] [--shadow-rust-analyzer PATH | --no-shadow]
//!            [rust-analyzer's arguments…]
//! kompoz-lsp --kate
//! kompoz-lsp --preview FILE [--line N | --line0 N]
//! kompoz-lsp --check [PACKAGE_DIR | -p NAME] [-- CARGO_CHECK_ARGS…]
//! ```

use kompoz_lsp::server::{self, Config};

const USAGE: &str = "\
usage: kompoz-lsp [--lsp] [--rust-analyzer PATH | --no-rust-analyzer] [--shadow-rust-analyzer PATH | --no-shadow]
                  [rust-analyzer's arguments...]
       kompoz-lsp --kate
       kompoz-lsp --preview FILE [--line N | --line0 N]
       kompoz-lsp --check [PACKAGE_DIR | -p NAME] [-- CARGO_CHECK_ARGS...]

  (no option), --lsp       the language server, on stdin/stdout: the Kotlin of kompoz! blocks and .kr files its own,
                           the Rust rust-analyzer's (the toolchain's, started when first needed); a Cargo.toml's
                           KompozR libraries checked for going together, on their lines, with quick fixes
  --rust-analyzer PATH     the rust-analyzer to run (default: rust-analyzer on PATH)
  --no-rust-analyzer       none: the Kotlin's answers only
  --shadow-rust-analyzer PATH
                           the rust-analyzer of the shadow project (rustc's errors on the Kotlin's lines, hovers of
                           the Rust it becomes; default: --rust-analyzer's, else rust-analyzer on PATH), started when
                           a package using KompozR has Kotlin open
  --no-shadow              no shadow project
  --kate                   Kate's highlighting for KompozR (.rs, .kr and Cargo.toml files), this server in its LSP
                           client's settings, and its
                           KompozR Preview command
  --preview FILE           FILE's previews (#[preview], @Preview) drawn into PNGs by its package's program, the one
                           at the line (1-based; --line0: 0-based, Kate's) opened in the system's image viewer
  --check                  the package's cargo check (the working directory's, PACKAGE_DIR's, or the workspace's
                           package NAME), rustc's errors and warnings on the lines of its Kotlin (.kr files, kompoz!
                           blocks) as rustc prints them, the Rust's place as a note; exit code 1 with errors
  --version, --help
";

fn main() {
    let mut config = Config::default();
    let (mut shadow, mut shadow_path): (bool, Option<std::path::PathBuf>) = (true, None);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--kate" => {
                let exe = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("kompoz-lsp"));
                match kompoz_lsp::kate::install(&exe) {
                    Ok(done) => {
                        print!("{done}");
                        return;
                    }
                    Err(e) => {
                        eprintln!("kompoz-lsp: {e}");
                        std::process::exit(1);
                    }
                }
            }
            "--preview" => {
                let file = args.next().unwrap_or_default();
                let rest: Vec<String> = args.by_ref().collect();
                let line = match rest.as_slice() {
                    [flag, n] if flag == "--line" => n.parse::<u32>().ok(),
                    [flag, n] if flag == "--line0" => n.parse::<u32>().ok().map(|n| n + 1),
                    [n] => n.parse::<u32>().ok(),
                    _ => None,
                };
                if file.is_empty() {
                    eprint!("kompoz-lsp: --preview takes a file\n{USAGE}");
                    std::process::exit(2);
                }
                match kompoz_lsp::preview::open_command(std::path::Path::new(&file), line) {
                    Ok(said) => {
                        print!("{said}");
                        return;
                    }
                    Err(e) => {
                        eprintln!("kompoz-lsp: {e}");
                        std::process::exit(1);
                    }
                }
            }
            "--check" => {
                let rest: Vec<String> = args.by_ref().collect();
                let split = rest.iter().position(|a| a == "--").unwrap_or(rest.len());
                let (ours, cargo) = (&rest[..split], rest.get(split + 1..).unwrap_or(&[]));
                let (path, name) = match ours {
                    [] => (None, None),
                    [flag, n] if flag == "-p" || flag == "--package" => (None, Some(n.as_str())),
                    [p] => (Some(p.as_str()), None),
                    _ => {
                        eprint!("kompoz-lsp: --check takes one package\n{USAGE}");
                        std::process::exit(2);
                    }
                };
                match kompoz_lsp::check::package_dir(path, name) {
                    Ok(dir) => std::process::exit(kompoz_lsp::check::run(&dir, cargo)),
                    Err(e) => {
                        eprintln!("kompoz-lsp: {e}");
                        std::process::exit(1);
                    }
                }
            }
            "--lsp" | "--stdio" => {}
            "--no-rust-analyzer" => config.rust_analyzer = None,
            "--no-shadow" => shadow = false,
            "--shadow-rust-analyzer" => match args.next() {
                Some(p) => shadow_path = Some(p.into()),
                None => {
                    eprint!("kompoz-lsp: --shadow-rust-analyzer takes a path\n{USAGE}");
                    std::process::exit(2);
                }
            },
            "--rust-analyzer" => match args.next() {
                Some(p) => config.rust_analyzer = Some(p.into()),
                None => {
                    eprint!("kompoz-lsp: --rust-analyzer takes a path\n{USAGE}");
                    std::process::exit(2);
                }
            },
            "--version" => {
                println!("kompoz-lsp {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--help" | "-h" => {
                print!("{USAGE}");
                return;
            }
            _ => {
                if let Some(p) = a.strip_prefix("--rust-analyzer=") {
                    config.rust_analyzer = Some(p.into());
                } else if let Some(p) = a.strip_prefix("--shadow-rust-analyzer=") {
                    shadow_path = Some(p.into());
                } else {
                    // (rust-analyzer's own, passed on)
                    config.analyzer_args.push(a);
                }
            }
        }
    }
    if shadow {
        config.shadow =
            Some(shadow_path.or_else(|| config.rust_analyzer.clone()).unwrap_or_else(|| "rust-analyzer".into()));
    }
    std::process::exit(server::run(config));
}
