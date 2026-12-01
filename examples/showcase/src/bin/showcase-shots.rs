//! The showcase's shots against its approved pictures (see showcase::shots).
//!
//! ```text
//! showcase-shots compare [--showcase <binary>] [--out <dir>]
//!     The showcase (by default the `showcase` beside this binary) shot into <dir> (target/showcase-shots), cut into
//!     its parts and compared with examples/showcase/reference: a report (also <dir>/report.txt; what differs beside
//!     it: <dir>/<config>/<part>.diff.png), and a failure if anything differs outside the regions
//!     reference/regions.txt lists.
//! showcase-shots reference [--showcase <binary>] [--out <dir>] [--note <text>]
//!     The showcase shot and cut so, into examples/showcase/reference (look at them, and have them approved, before
//!     committing them); what made them in reference/REVISION.
//! ```

use showcase::shots::{self, APP_TOP, Config};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let here = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default();
    let out = arg(&args, "--out")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/showcase-shots"));
    let binary = arg(&args, "--showcase").map(PathBuf::from).unwrap_or_else(|| here.join("showcase"));
    let result = match args.first().map(String::as_str) {
        Some("compare") => compare(&binary, &out),
        Some("reference") => reference(&binary, &out, arg(&args, "--note").as_deref()),
        _ => Err("usage: showcase-shots compare [--showcase <binary>] [--out <dir>] | showcase-shots reference \
                  [--showcase <binary>] [--out <dir>] [--note <text>]"
            .to_string()),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("showcase-shots: {e}");
            ExitCode::FAILURE
        }
    }
}

fn compare(binary: &Path, out: &Path) -> Result<bool, String> {
    let reference = shots::reference_dir();
    let regions = shots::read_regions(&reference.join("regions.txt"))?;
    let mut comparisons = Vec::new();
    for config in Config::all() {
        let dir = out.join(config.name());
        shots::shoot(binary, config, &dir)?;
        let parts = shots::run_parts(&dir, config, APP_TOP)?;
        comparisons.extend(shots::compare(config, &parts, &reference, &regions, &dir));
    }
    let report = shots::report(&comparisons);
    print!("{report}");
    let _ = std::fs::write(out.join("report.txt"), &report);
    let ok = shots::all_match(&comparisons);
    println!("{}", if ok { "the shots match the references (outside the listed regions)" } else { "the shots differ" });
    Ok(ok)
}

fn reference(binary: &Path, out: &Path, note: Option<&str>) -> Result<bool, String> {
    let reference = shots::reference_dir();
    for config in Config::all() {
        let dir = out.join(config.name());
        shots::shoot(binary, config, &dir)?;
        let parts = shots::run_parts(&dir, config, APP_TOP)?;
        let to = reference.join(config.name());
        let _ = std::fs::remove_dir_all(&to);
        shots::save_parts(&parts, &to)?;
    }
    let text = format!(
        "The showcase's own pictures, shot by `showcase-shots reference` (headless, lavapipe, the fonts of fonts/ \
         alone){}.\n",
        note.map(|n| format!(": {n}")).unwrap_or_default()
    );
    std::fs::write(reference.join("REVISION"), text).map_err(|e| e.to_string())?;
    Ok(true)
}
