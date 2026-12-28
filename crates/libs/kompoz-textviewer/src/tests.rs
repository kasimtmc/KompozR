use crate::*;

fn doc(text: &str) -> TextDocument {
    let d = TextDocument::from_bytes(text.as_bytes().to_vec(), "t.txt");
    d.index_all().unwrap();
    d
}

#[test]
fn rows_and_lines_of_a_text() {
    let d = doc("one\r\ntwo\n\tthree\nlast");
    assert!(d.is_indexed());
    assert_eq!((d.row_count(), d.line_count()), (4, 4));
    let rows = d.rows(0, 10);
    assert_eq!(rows.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["one", "two", "    three", "last"]);
    assert_eq!(rows.iter().map(|r| r.line_number).collect::<Vec<_>>(), [1, 2, 3, 4]);
    assert!(rows.iter().all(|r| !r.is_continuation && r.ends_line));
    assert_eq!(d.max_columns(), 9);
    assert_eq!(d.text(1, 3), "two\n    three\n");
    assert_eq!(d.row(9), None);
    // (a last line end makes no empty row; an empty text has none; a byte order mark isn't text)
    assert_eq!(doc("a\nb\n").row_count(), 2);
    assert_eq!(doc("").row_count(), 0);
    let bom = doc("\u{feff}hello\nworld");
    assert_eq!(bom.row(0).unwrap().text, "hello");
    assert_eq!(bom.row(1).unwrap().text, "world");
    // (bytes that aren't UTF-8)
    let d = TextDocument::from_bytes(b"ok\n\xff\xfe bad\n".to_vec(), "b");
    d.index_all().unwrap();
    assert_eq!(d.row(1).unwrap().text, "\u{fffd}\u{fffd} bad");
}

#[test]
fn many_rows_across_blocks_and_pieces() {
    let text: String = (1..=1000).map(|i| format!("line {i}\n")).collect();
    let d = TextDocument::from_bytes(text.into_bytes(), "big");
    // (found a piece at a time: rows readable as they are found)
    assert!(d.index_more(1000).unwrap());
    let partial = d.row_count();
    assert!(partial > 50 && partial < 1000, "{partial}");
    assert_eq!(d.row(partial - 1).unwrap().text, format!("line {partial}"));
    assert_eq!(d.row(partial), None);
    d.index_all().unwrap();
    assert_eq!(d.row_count(), 1000);
    for r in [0u64, 63, 64, 65, 127, 128, 500, 999] {
        assert_eq!(d.row(r).unwrap().text, format!("line {}", r + 1));
        assert_eq!(d.row(r).unwrap().line_number, r + 1);
    }
    assert_eq!(d.row_of_line(1), 0);
    assert_eq!(d.row_of_line(65), 64);
    assert_eq!(d.row_of_line(1000), 999);
    assert_eq!(d.row_of_line(5000), 999);
    assert_eq!(d.rows(60, 70).len(), 10);
}

#[test]
fn a_long_line_goes_on_in_rows_of_its_own() {
    // (a line of 10 000 characters, two bytes each, cut where a character starts)
    let long: String = "ğ".repeat(10_000);
    let text = format!("first\n{long}\nafter\n");
    let d = TextDocument::from_bytes(text.into_bytes(), "long");
    d.index_all().unwrap();
    assert_eq!(d.line_count(), 3);
    let rows = d.rows(0, 100);
    assert_eq!(rows.len(), 2 + 20_000_usize.div_ceil(MAX_ROW_BYTES));
    assert_eq!(rows[1].line_number, 2);
    assert!(!rows[1].is_continuation && !rows[1].ends_line);
    assert!(rows[2].is_continuation && rows[2].line_number == 2);
    let last = rows.len() - 2;
    assert!(rows[last].is_continuation && rows[last].ends_line);
    assert_eq!(rows[last + 1].text, "after");
    assert_eq!(rows[last + 1].line_number, 3);
    let joined: String = rows[1..=last].iter().map(|r| r.text.as_str()).collect();
    assert_eq!(joined, long);
    assert!(rows[1..=last].iter().all(|r| r.text.len() <= MAX_ROW_BYTES));
    assert_eq!(d.row_of_line(3), (last + 1) as u64);
    assert_eq!(d.text(1, last as u64 + 1), format!("{long}\n"));
}

#[test]
fn files_are_read_in_pieces() {
    let path = std::env::temp_dir().join(format!("kompoz-textviewer-{}.rs", std::process::id()));
    let text: String = (0..5000).map(|i| format!("fn f{i}() {{}}\n")).collect();
    std::fs::write(&path, &text).unwrap();
    let d = TextDocument::open(&path).unwrap();
    assert_eq!(d.name(), path.file_name().unwrap().to_str().unwrap());
    assert_eq!(d.byte_len(), text.len() as u64);
    d.index_all().unwrap();
    assert_eq!(d.row_count(), 5000);
    assert_eq!(d.row(4321).unwrap().text, "fn f4321() {}");
    assert!((d.index_progress() - 1.0).abs() < 1e-6);
    std::fs::remove_file(&path).unwrap();
    assert!(TextDocument::open(&path).is_err());
    assert!(TextDocument::open(std::env::temp_dir()).is_err());
}

#[test]
fn search_in_rows() {
    assert_eq!(find_in_row("abcabc", "bc", false), [(1, 3), (4, 6)]);
    assert_eq!(find_in_row("aaaa", "aa", false), [(0, 2), (2, 4)]);
    assert_eq!(find_in_row("Hello HELLO", "hello", true), [(0, 5), (6, 11)]);
    assert_eq!(find_in_row("Iİı ŞEHIR şehir", "şehir", true), [(6, 12), (13, 19)]);
    assert!(find_in_row("abc", "", false).is_empty());
    let text: String =
        (0..300).map(|i| if i % 7 == 0 { "needle here\n".to_string() } else { "hay\n".to_string() }).collect();
    let d = doc(&text);
    let all = search_rows(&d, "needle", false, 0, d.row_count(), usize::MAX);
    assert_eq!(all.len(), 43);
    assert_eq!(all[1], TextMatch { row: 7, start: 0, end: 6 });
    assert_eq!(search_rows(&d, "needle", false, 0, d.row_count(), 5).len(), 5);
    assert_eq!(search_rows(&d, "NEEDLE", true, 100, 200, usize::MAX).len(), 14);
}

fn classes(language: &SyntaxLanguage, text: &str) -> Vec<(String, TokenClass)> {
    let (tokens, _) = language.highlight(text, HighlightState::Normal, true);
    tokens.iter().map(|t| (text[t.start..t.end].to_string(), t.class)).collect()
}

#[test]
fn highlighting_keywords_strings_comments_numbers() {
    use TokenClass::*;
    let rust = SyntaxLanguage::rust();
    assert_eq!(
        classes(&rust, r#"#[derive(Debug)] pub fn main() -> u32 { let s = "a\"b"; 0x1F + 1.5e-3 } // done"#),
        [
            ("#[derive".into(), Annotation),
            ("Debug".into(), Type),
            ("pub".into(), Keyword),
            ("fn".into(), Keyword),
            ("u32".into(), Type),
            ("let".into(), Keyword),
            ("\"a\\\"b\"".into(), String),
            ("0x1F".into(), Number),
            ("1.5e-3".into(), Number),
            ("// done".into(), Comment),
        ]
    );
    // (a lifetime isn't a character literal; a char is)
    assert_eq!(
        classes(&rust, "fn f<'a>(c: char) { 'x' }"),
        [("fn".into(), Keyword), ("char".into(), Type), ("'x'".into(), String)]
    );
    assert_eq!(classes(&rust, r"'\n' '\''"), [("'\\n'".into(), String), ("'\\''".into(), String)]);
    // (a range's dots end a number; a name's digits aren't one)
    assert_eq!(classes(&rust, "0..10 x1"), [("0".into(), Number), ("10".into(), Number)]);
    let kotlin = SyntaxLanguage::kotlin();
    assert_eq!(
        classes(&kotlin, "@Kompozable fun Greeting(name: String)"),
        [
            ("@Kompozable".into(), Annotation),
            ("fun".into(), Keyword),
            ("Greeting".into(), Type),
            ("String".into(), Type),
        ]
    );
    let sql = SyntaxLanguage::sql();
    assert_eq!(
        classes(&sql, "SELECT name FROM t -- all"),
        [("SELECT".into(), Keyword), ("FROM".into(), Keyword), ("-- all".into(), Comment),]
    );
    let python = SyntaxLanguage::python();
    assert_eq!(
        classes(&python, "def f(): return 'x' # c"),
        [("def".into(), Keyword), ("return".into(), Keyword), ("'x'".into(), String), ("# c".into(), Comment),]
    );
    assert!(classes(&SyntaxLanguage::plain_text(), "fn main() { 1 }").is_empty());
}

#[test]
fn what_is_open_goes_on_to_the_next_row() {
    use TokenClass::*;
    let rust = SyntaxLanguage::rust();
    let (t, s) = rust.highlight("let a = 1; /* open", HighlightState::Normal, true);
    assert_eq!(t.last().map(|t| t.class), Some(Comment));
    assert!(matches!(s, HighlightState::BlockComment { .. }));
    // (Rust's comments nest)
    let (t, s) = rust.highlight("still /* inner */ in */ fn", s, true);
    assert_eq!(t[0], Token { start: 0, end: 23, class: Comment });
    assert_eq!(t[1].class, Keyword);
    assert_eq!(s, HighlightState::Normal);
    // (a string over lines; Kotlin's raw string)
    let (_, s) = rust.highlight("let s = \"first", HighlightState::Normal, true);
    assert!(matches!(s, HighlightState::String { .. }));
    let (t, s) = rust.highlight("second\"; let", s, true);
    assert_eq!((t[0].end, t[0].class), (7, String));
    assert_eq!(s, HighlightState::Normal);
    let kotlin = SyntaxLanguage::kotlin();
    let (_, s) = kotlin.highlight("val x = \"\"\"raw", HighlightState::Normal, true);
    assert!(matches!(s, HighlightState::String { .. }));
    // (a string that doesn't go on over lines ends with its line, not with a long line's piece)
    let (_, s) = kotlin.highlight("val y = \"open", HighlightState::Normal, true);
    assert_eq!(s, HighlightState::Normal);
    let (_, s) = kotlin.highlight("val y = \"open", HighlightState::Normal, false);
    assert!(matches!(s, HighlightState::String { .. }));
}

#[test]
fn languages_by_file_name_and_first_line() {
    let name = |n: &str| SyntaxLanguage::for_file_name(n).map(|l| l.name);
    assert_eq!(name("main.rs").as_deref(), Some("Rust"));
    assert_eq!(name("/a/b/App.KT").as_deref(), Some("Kotlin"));
    assert_eq!(name("screen.kr").as_deref(), Some("Kotlin"));
    assert_eq!(name("Makefile").as_deref(), Some("Makefile"));
    assert_eq!(name("Dockerfile").as_deref(), Some("Shell"));
    assert_eq!(name("index.html").as_deref(), Some("XML"));
    assert_eq!(name("Cargo.toml").as_deref(), Some("TOML"));
    assert_eq!(name("notes.txt"), None);
    assert_eq!(name(".bashrc").as_deref(), Some("Shell"));
    assert_eq!(name(".hidden"), None);
    let first = |l: &str| SyntaxLanguage::for_first_line(l).map(|l| l.name);
    assert_eq!(first("#!/usr/bin/env python3").as_deref(), Some("Python"));
    assert_eq!(first("#!/bin/sh").as_deref(), Some("Shell"));
    assert_eq!(first("<?xml version=\"1.0\"?>").as_deref(), Some("XML"));
    assert_eq!(first("hello"), None);
    assert_eq!(SyntaxLanguage::built_in().len(), 23);
    // (an app's own)
    let zig = SyntaxLanguage::new("Zig").keywords(&["fn", "const"]).line_comment("//");
    assert_eq!(classes(&zig, "const x = 1; // y").len(), 3);
}
