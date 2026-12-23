// A `.kr` file's errors (`kompoz_file!`): its tokens all have the call's span, so ours name the file's
// `file:line:column` in the message (a parse error, what Kotlin's rules refuse) and rustc's (a `String` where an `Int`
// goes) are at the call. A `.kt` file isn't read: KompozR's Kotlin files are `.kr`.

use kompoz::prelude::*;

kompoz_file!("tests/compile-fail/parse_error.kr");

kompoz_file!("tests/compile-fail/type_error.kr");

kompoz_file!("tests/compile-fail/old_name.kt");

fn main() {}
