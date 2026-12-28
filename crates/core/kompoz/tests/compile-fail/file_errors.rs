// A `.kr` file's errors (`kompoz_file!`) are on the file's own lines: ours (a parse error, what Kotlin's rules
// refuse), which name its `file:line:column` in the message too, and rustc's in the Rust it becomes (a `String` where
// an `Int` goes). rustc shows them in the file's copy the macro keeps under the target directory (`kompoz-kr/`: the
// same text at the same lines and columns, written as Rust's lexer reads it), so the paths here are trybuild's
// `$DIR/` (its first form of a path: the file's name alone). A `.kt` file isn't read: KompozR's Kotlin files are
// `.kr`.

use kompoz::prelude::*;

kompoz_file!("tests/compile-fail/parse_error.kr");

kompoz_file!("tests/compile-fail/type_error.kr");

kompoz_file!("tests/compile-fail/old_name.kt");

fn main() {}
