//! What the compiler says when the Kotlin is wrong, in `kompoz! { … }` and in a `.kr` file (`kompoz_file!`): our
//! errors (a parse error, what Kotlin itself refuses) at the Kotlin token, a `.kr` file's with its `file:line:column`
//! in the message; rustc's errors in the Rust the Kotlin becomes on the Kotlin token (a `.kr` file's too, (stage 20) in
//! the copy of it `kompoz_file!` keeps under the target directory: the same lines and columns);
//! what Rust's lexer rejects in `kompoz!`, rustc's error and ours saying what to write (or to use a `.kr` file);
//! what `#[preview]` refuses, and previews that compile, link and are found.

use std::path::Path;

#[test]
fn compile_fail() {
    // trybuild compiles the cases as a crate of its own, in the target directory's tests/trybuild/kompoz, and
    // `kompoz_file!` reads relative to the crate's directory: the cases' `.kr` files go there too.
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).parent().expect("the target directory");
    let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/compile-fail");
    let copies = target.join("tests/trybuild/kompoz/tests/compile-fail");
    std::fs::create_dir_all(&copies).expect("trybuild's crate's directory");
    for entry in std::fs::read_dir(&cases).expect("tests/compile-fail") {
        let path = entry.expect("a case").path();
        if path.extension().is_some_and(|e| e == "kr") {
            std::fs::copy(&path, copies.join(path.file_name().unwrap())).expect("a .kr case copied");
        }
    }
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/compile-fail/*.rs");
    // (stage 16 T1) `#[preview]` and `@Preview` expanded, linked and the program's previews read back.
    t.pass("tests/preview-pass/*.rs");
}
