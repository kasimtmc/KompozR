//! Simple syntax highlighting: a language's words, comments, strings and numbers found row by row, what is open at a
//! row's end (a block comment, a string over lines) carried to the next ([`HighlightState`]). A language is data
//! ([`SyntaxLanguage`]): the built-in ones, or an app's own.

/// What a token of a row is (its color: the viewer's colors).
///
/// Kotlin: `TokenClass`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum TokenClass {
    /// Anything else (names, operators): the text's own color.
    #[default]
    Plain,
    /// A keyword of the language (`fun`, `if`, `return`; `true`, `null`).
    Keyword,
    /// A type's name (the language's own, `Int`, `u32`; a capitalized name where the language names types so).
    Type,
    /// A string or a character literal.
    String,
    /// A comment.
    Comment,
    /// A number.
    Number,
    /// An annotation, an attribute, a decorator (`@Kompozable`, `#[derive`, `@property`).
    Annotation,
}

/// A token: a row's bytes `start` to `end` (as an `AnnotatedString`'s offsets) and what they are.
///
/// Kotlin: `Token`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Token {
    pub start: usize,
    pub end: usize,
    pub class: TokenClass,
}

/// A language's string or character literal: from `open` to `close`, `escape` taking the character after it as text,
/// going on over lines where `multiline` says; `short` for a character literal that holds one character (or one
/// escape) — Rust's `'a'` and not its lifetime `'a`.
///
/// Kotlin: `StringRule`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct StringRule {
    pub open: String,
    pub close: String,
    pub escape: Option<char>,
    pub multiline: bool,
    pub short: bool,
}

impl StringRule {
    /// A string from `open` to `close`, `\` escaping, on one line.
    pub fn new(open: &str, close: &str) -> StringRule {
        StringRule { open: open.into(), close: close.into(), escape: Some('\\'), multiline: false, short: false }
    }

    /// The same going on over lines.
    pub fn multiline(mut self) -> StringRule {
        self.multiline = true;
        self
    }

    /// The same without an escape (a raw string).
    pub fn raw(mut self) -> StringRule {
        self.escape = None;
        self
    }

    /// The same holding one character (a character literal).
    pub fn short(mut self) -> StringRule {
        self.short = true;
        self
    }
}

/// What is open at a row's end, carried to the next: nothing, a block comment (its rule, how deep where they nest), a
/// string (its rule).
///
/// Kotlin: `HighlightState`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum HighlightState {
    #[default]
    Normal,
    BlockComment {
        rule: u8,
        depth: u16,
    },
    String {
        rule: u8,
    },
}

/// A language as the highlighter knows it: its words, comments and literals. The built-in ones by name
/// ([`SyntaxLanguage::rust`] …) or by a file's name ([`SyntaxLanguage::for_file_name`]); an app's own made the same
/// way (`SyntaxLanguage::new("Zig").keywords(&[…]).line_comment("//")`).
///
/// Kotlin: `SyntaxLanguage`
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct SyntaxLanguage {
    /// Its name ("Rust").
    pub name: String,
    /// Its keywords (sorted as they are given: looked up by search).
    pub keywords: Vec<String>,
    /// Its own types' names.
    pub types: Vec<String>,
    /// What starts a comment to the line's end (`//`, `#`, `--`).
    pub line_comments: Vec<String>,
    /// What opens and closes a block comment (`/*`, `*/`).
    pub block_comments: Vec<(String, String)>,
    /// Whether block comments nest (Rust's, Kotlin's, Swift's).
    pub nested_comments: bool,
    /// Its literals, tried in their order (the longest opening first: `"""` before `"`).
    pub strings: Vec<StringRule>,
    /// What starts an annotation, the name after it with it (`@`, `#[`).
    pub annotations: Vec<String>,
    /// Whether its words are told whatever their case (SQL's).
    pub ignore_case: bool,
    /// Whether a name starting with a capital letter is a type's (Kotlin, Java, Rust).
    pub capitalized_types: bool,
    /// Characters a name may hold besides letters, digits and `_` (`$` in JavaScript, `-` in CSS).
    pub name_characters: String,
    /// Whether its numbers are told (every language's but plain text's).
    pub numbers: bool,
}

fn strings(words: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = words.iter().map(|w| w.to_string()).collect();
    v.sort();
    v.dedup();
    v
}

impl SyntaxLanguage {
    /// A language of that name with nothing to tell but its numbers, to add to.
    pub fn new(name: &str) -> SyntaxLanguage {
        SyntaxLanguage { name: name.into(), numbers: true, ..Default::default() }
    }

    /// Its keywords.
    pub fn keywords(mut self, words: &[&str]) -> SyntaxLanguage {
        self.keywords = strings(words);
        if self.ignore_case {
            self.keywords = self.keywords.iter().map(|w| w.to_lowercase()).collect();
            self.keywords.sort();
            self.keywords.dedup();
        }
        self
    }

    /// Its own types' names.
    pub fn types(mut self, words: &[&str]) -> SyntaxLanguage {
        self.types = strings(words);
        self
    }

    /// A comment to the line's end.
    pub fn line_comment(mut self, start: &str) -> SyntaxLanguage {
        self.line_comments.push(start.into());
        self
    }

    /// A block comment.
    pub fn block_comment(mut self, open: &str, close: &str) -> SyntaxLanguage {
        self.block_comments.push((open.into(), close.into()));
        self
    }

    /// Block comments nest.
    pub fn nested_comments(mut self) -> SyntaxLanguage {
        self.nested_comments = true;
        self
    }

    /// A literal.
    pub fn string(mut self, rule: StringRule) -> SyntaxLanguage {
        self.strings.push(rule);
        self
    }

    /// An annotation's start.
    pub fn annotation(mut self, start: &str) -> SyntaxLanguage {
        self.annotations.push(start.into());
        self
    }

    /// Its words told whatever their case.
    pub fn ignore_case(mut self) -> SyntaxLanguage {
        self.ignore_case = true;
        self.keywords = self.keywords.iter().map(|w| w.to_lowercase()).collect();
        self.keywords.sort();
        self
    }

    /// Capitalized names are types'.
    pub fn capitalized_types(mut self) -> SyntaxLanguage {
        self.capitalized_types = true;
        self
    }

    /// Characters a name may hold besides letters, digits and `_`.
    pub fn name_characters(mut self, characters: &str) -> SyntaxLanguage {
        self.name_characters = characters.into();
        self
    }

    /// Plain text: nothing highlighted.
    pub fn plain_text() -> SyntaxLanguage {
        SyntaxLanguage { numbers: false, ..SyntaxLanguage::new("Text") }
    }

    fn c_like(name: &str) -> SyntaxLanguage {
        SyntaxLanguage::new(name)
            .line_comment("//")
            .block_comment("/*", "*/")
            .string(StringRule::new("\"", "\""))
            .string(StringRule::new("'", "'").short())
    }

    /// Rust.
    pub fn rust() -> SyntaxLanguage {
        SyntaxLanguage::new("Rust")
            .keywords(&[
                "as",
                "async",
                "await",
                "break",
                "const",
                "continue",
                "crate",
                "dyn",
                "else",
                "enum",
                "extern",
                "false",
                "fn",
                "for",
                "if",
                "impl",
                "in",
                "let",
                "loop",
                "match",
                "mod",
                "move",
                "mut",
                "pub",
                "ref",
                "return",
                "self",
                "Self",
                "static",
                "struct",
                "super",
                "trait",
                "true",
                "type",
                "unsafe",
                "use",
                "where",
                "while",
                "yield",
                "macro_rules",
                "union",
            ])
            .types(&[
                "bool", "char", "f32", "f64", "i8", "i16", "i32", "i64", "i128", "isize", "str", "u8", "u16", "u32",
                "u64", "u128", "usize",
            ])
            .line_comment("//")
            .block_comment("/*", "*/")
            .nested_comments()
            .string(StringRule::new("r#\"", "\"#").raw().multiline())
            .string(StringRule::new("r\"", "\"").raw().multiline())
            .string(StringRule::new("b\"", "\"").multiline())
            .string(StringRule::new("\"", "\"").multiline())
            .string(StringRule::new("b'", "'").short())
            .string(StringRule::new("'", "'").short())
            .annotation("#![")
            .annotation("#[")
            .capitalized_types()
    }

    /// Kotlin (and KompozR's `.kr` files).
    pub fn kotlin() -> SyntaxLanguage {
        SyntaxLanguage::new("Kotlin")
            .keywords(&[
                "abstract",
                "annotation",
                "as",
                "break",
                "by",
                "catch",
                "class",
                "companion",
                "const",
                "constructor",
                "continue",
                "crossinline",
                "data",
                "do",
                "else",
                "enum",
                "external",
                "false",
                "final",
                "finally",
                "for",
                "fun",
                "get",
                "if",
                "import",
                "in",
                "infix",
                "init",
                "inline",
                "inner",
                "interface",
                "internal",
                "is",
                "lateinit",
                "noinline",
                "null",
                "object",
                "open",
                "operator",
                "out",
                "override",
                "package",
                "private",
                "protected",
                "public",
                "reified",
                "return",
                "sealed",
                "set",
                "super",
                "suspend",
                "tailrec",
                "this",
                "throw",
                "true",
                "try",
                "typealias",
                "val",
                "value",
                "var",
                "vararg",
                "when",
                "where",
                "while",
            ])
            .line_comment("//")
            .block_comment("/*", "*/")
            .nested_comments()
            .string(StringRule::new("\"\"\"", "\"\"\"").raw().multiline())
            .string(StringRule::new("\"", "\""))
            .string(StringRule::new("'", "'").short())
            .annotation("@")
            .capitalized_types()
    }

    /// Java.
    pub fn java() -> SyntaxLanguage {
        SyntaxLanguage::c_like("Java")
            .keywords(&[
                "abstract",
                "assert",
                "break",
                "case",
                "catch",
                "class",
                "const",
                "continue",
                "default",
                "do",
                "else",
                "enum",
                "extends",
                "false",
                "final",
                "finally",
                "for",
                "goto",
                "if",
                "implements",
                "import",
                "instanceof",
                "interface",
                "native",
                "new",
                "null",
                "package",
                "private",
                "protected",
                "public",
                "record",
                "return",
                "sealed",
                "static",
                "strictfp",
                "super",
                "switch",
                "synchronized",
                "this",
                "throw",
                "throws",
                "transient",
                "true",
                "try",
                "var",
                "void",
                "volatile",
                "while",
                "yield",
            ])
            .types(&["boolean", "byte", "char", "double", "float", "int", "long", "short"])
            .string(StringRule::new("\"\"\"", "\"\"\"").multiline())
            .annotation("@")
            .capitalized_types()
    }

    /// C.
    pub fn c() -> SyntaxLanguage {
        SyntaxLanguage::c_like("C")
            .keywords(&[
                "auto", "break", "case", "const", "continue", "default", "do", "else", "enum", "extern", "for", "goto",
                "if", "inline", "register", "restrict", "return", "sizeof", "static", "struct", "switch", "typedef",
                "union", "volatile", "while", "NULL", "true", "false", "#include", "#define", "#if", "#ifdef",
                "#ifndef", "#else", "#elif", "#endif", "#pragma", "#undef",
            ])
            .types(&[
                "bool", "char", "double", "float", "int", "long", "short", "signed", "unsigned", "void", "size_t",
                "int8_t", "int16_t", "int32_t", "int64_t", "uint8_t", "uint16_t", "uint32_t", "uint64_t",
            ])
            .name_characters("#")
    }

    /// C++.
    pub fn cpp() -> SyntaxLanguage {
        let mut c = SyntaxLanguage::c();
        let mut words: Vec<String> = c.keywords.clone();
        words.extend(
            [
                "alignas",
                "alignof",
                "catch",
                "class",
                "concept",
                "constexpr",
                "consteval",
                "constinit",
                "co_await",
                "co_return",
                "co_yield",
                "decltype",
                "delete",
                "explicit",
                "export",
                "final",
                "friend",
                "mutable",
                "namespace",
                "new",
                "noexcept",
                "nullptr",
                "operator",
                "override",
                "private",
                "protected",
                "public",
                "requires",
                "static_assert",
                "template",
                "this",
                "throw",
                "try",
                "typename",
                "using",
                "virtual",
            ]
            .iter()
            .map(|w| w.to_string()),
        );
        c.name = "C++".into();
        c = c.keywords(&words.iter().map(String::as_str).collect::<Vec<_>>());
        c.strings.insert(0, StringRule::new("R\"(", ")\"").raw().multiline());
        c.capitalized_types = true;
        c
    }

    /// C#.
    pub fn csharp() -> SyntaxLanguage {
        SyntaxLanguage::c_like("C#")
            .keywords(&[
                "abstract",
                "as",
                "async",
                "await",
                "base",
                "break",
                "case",
                "catch",
                "checked",
                "class",
                "const",
                "continue",
                "default",
                "delegate",
                "do",
                "else",
                "enum",
                "event",
                "explicit",
                "extern",
                "false",
                "finally",
                "fixed",
                "for",
                "foreach",
                "goto",
                "if",
                "implicit",
                "in",
                "interface",
                "internal",
                "is",
                "lock",
                "namespace",
                "new",
                "null",
                "operator",
                "out",
                "override",
                "params",
                "private",
                "protected",
                "public",
                "readonly",
                "record",
                "ref",
                "return",
                "sealed",
                "sizeof",
                "stackalloc",
                "static",
                "struct",
                "switch",
                "this",
                "throw",
                "true",
                "try",
                "typeof",
                "unchecked",
                "unsafe",
                "using",
                "var",
                "virtual",
                "void",
                "volatile",
                "while",
                "yield",
            ])
            .types(&[
                "bool", "byte", "char", "decimal", "double", "float", "int", "long", "object", "sbyte", "short",
                "string", "uint", "ulong", "ushort",
            ])
            .string(StringRule::new("@\"", "\"").raw().multiline())
            .annotation("[")
            .capitalized_types()
    }

    /// JavaScript.
    pub fn javascript() -> SyntaxLanguage {
        SyntaxLanguage::new("JavaScript")
            .keywords(&[
                "async",
                "await",
                "break",
                "case",
                "catch",
                "class",
                "const",
                "continue",
                "debugger",
                "default",
                "delete",
                "do",
                "else",
                "export",
                "extends",
                "false",
                "finally",
                "for",
                "from",
                "function",
                "if",
                "import",
                "in",
                "instanceof",
                "let",
                "new",
                "null",
                "of",
                "return",
                "static",
                "super",
                "switch",
                "this",
                "throw",
                "true",
                "try",
                "typeof",
                "undefined",
                "var",
                "void",
                "while",
                "with",
                "yield",
            ])
            .line_comment("//")
            .block_comment("/*", "*/")
            .string(StringRule::new("`", "`").multiline())
            .string(StringRule::new("\"", "\""))
            .string(StringRule::new("'", "'"))
            .annotation("@")
            .name_characters("$")
    }

    /// TypeScript.
    pub fn typescript() -> SyntaxLanguage {
        let mut ts = SyntaxLanguage::javascript();
        let mut words = ts.keywords.clone();
        words.extend(
            [
                "abstract",
                "any",
                "as",
                "declare",
                "enum",
                "implements",
                "interface",
                "keyof",
                "namespace",
                "never",
                "private",
                "protected",
                "public",
                "readonly",
                "satisfies",
                "type",
                "unknown",
            ]
            .iter()
            .map(|w| w.to_string()),
        );
        ts.name = "TypeScript".into();
        ts.types = strings(&["bigint", "boolean", "number", "object", "string", "symbol", "void"]);
        ts.keywords(&words.iter().map(String::as_str).collect::<Vec<_>>()).capitalized_types()
    }

    /// Python.
    pub fn python() -> SyntaxLanguage {
        SyntaxLanguage::new("Python")
            .keywords(&[
                "False", "None", "True", "and", "as", "assert", "async", "await", "break", "case", "class", "continue",
                "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is",
                "lambda", "match", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with", "yield",
                "self",
            ])
            .types(&["bool", "bytes", "dict", "float", "int", "list", "object", "set", "str", "tuple"])
            .line_comment("#")
            .string(StringRule::new("\"\"\"", "\"\"\"").multiline())
            .string(StringRule::new("'''", "'''").multiline())
            .string(StringRule::new("\"", "\""))
            .string(StringRule::new("'", "'"))
            .annotation("@")
    }

    /// Go.
    pub fn go() -> SyntaxLanguage {
        SyntaxLanguage::new("Go")
            .keywords(&[
                "break",
                "case",
                "chan",
                "const",
                "continue",
                "default",
                "defer",
                "else",
                "fallthrough",
                "false",
                "for",
                "func",
                "go",
                "goto",
                "if",
                "import",
                "interface",
                "iota",
                "map",
                "nil",
                "package",
                "range",
                "return",
                "select",
                "struct",
                "switch",
                "true",
                "type",
                "var",
            ])
            .types(&[
                "any",
                "bool",
                "byte",
                "complex64",
                "complex128",
                "error",
                "float32",
                "float64",
                "int",
                "int8",
                "int16",
                "int32",
                "int64",
                "rune",
                "string",
                "uint",
                "uint8",
                "uint16",
                "uint32",
                "uint64",
                "uintptr",
            ])
            .line_comment("//")
            .block_comment("/*", "*/")
            .string(StringRule::new("`", "`").raw().multiline())
            .string(StringRule::new("\"", "\""))
            .string(StringRule::new("'", "'").short())
    }

    /// Swift.
    pub fn swift() -> SyntaxLanguage {
        SyntaxLanguage::new("Swift")
            .keywords(&[
                "actor",
                "as",
                "associatedtype",
                "async",
                "await",
                "break",
                "case",
                "catch",
                "class",
                "continue",
                "default",
                "defer",
                "deinit",
                "do",
                "else",
                "enum",
                "extension",
                "fallthrough",
                "false",
                "fileprivate",
                "for",
                "func",
                "guard",
                "if",
                "import",
                "in",
                "init",
                "inout",
                "internal",
                "is",
                "let",
                "nil",
                "open",
                "operator",
                "private",
                "protocol",
                "public",
                "repeat",
                "rethrows",
                "return",
                "self",
                "Self",
                "static",
                "struct",
                "subscript",
                "super",
                "switch",
                "throw",
                "throws",
                "true",
                "try",
                "typealias",
                "var",
                "where",
                "while",
            ])
            .line_comment("//")
            .block_comment("/*", "*/")
            .nested_comments()
            .string(StringRule::new("\"\"\"", "\"\"\"").multiline())
            .string(StringRule::new("\"", "\""))
            .annotation("@")
            .capitalized_types()
    }

    /// Dart.
    pub fn dart() -> SyntaxLanguage {
        SyntaxLanguage::c_like("Dart")
            .keywords(&[
                "abstract",
                "as",
                "async",
                "await",
                "break",
                "case",
                "catch",
                "class",
                "const",
                "continue",
                "default",
                "do",
                "dynamic",
                "else",
                "enum",
                "export",
                "extends",
                "extension",
                "factory",
                "false",
                "final",
                "finally",
                "for",
                "get",
                "if",
                "implements",
                "import",
                "in",
                "is",
                "late",
                "library",
                "mixin",
                "new",
                "null",
                "on",
                "part",
                "required",
                "return",
                "set",
                "static",
                "super",
                "switch",
                "this",
                "throw",
                "true",
                "try",
                "typedef",
                "var",
                "void",
                "while",
                "with",
                "yield",
            ])
            .annotation("@")
            .capitalized_types()
    }

    /// A shell script (sh, bash, zsh).
    pub fn shell() -> SyntaxLanguage {
        SyntaxLanguage::new("Shell")
            .keywords(&[
                "case", "do", "done", "elif", "else", "esac", "export", "fi", "for", "function", "if", "in", "local",
                "return", "select", "then", "until", "while", "echo", "exit", "source", "set", "unset", "readonly",
                "shift", "trap", "cd", "eval", "exec",
            ])
            .line_comment("#")
            .string(StringRule::new("\"", "\"").multiline())
            .string(StringRule::new("'", "'").raw().multiline())
            .name_characters("-")
    }

    /// Ruby.
    pub fn ruby() -> SyntaxLanguage {
        SyntaxLanguage::new("Ruby")
            .keywords(&[
                "BEGIN", "END", "alias", "and", "begin", "break", "case", "class", "def", "defined?", "do", "else",
                "elsif", "end", "ensure", "false", "for", "if", "in", "module", "next", "nil", "not", "or", "redo",
                "require", "rescue", "retry", "return", "self", "super", "then", "true", "undef", "unless", "until",
                "when", "while", "yield",
            ])
            .line_comment("#")
            .block_comment("=begin", "=end")
            .string(StringRule::new("\"", "\"").multiline())
            .string(StringRule::new("'", "'").multiline())
            .annotation("@")
            .capitalized_types()
    }

    /// PHP.
    pub fn php() -> SyntaxLanguage {
        SyntaxLanguage::c_like("PHP")
            .keywords(&[
                "abstract",
                "and",
                "array",
                "as",
                "break",
                "case",
                "catch",
                "class",
                "clone",
                "const",
                "continue",
                "declare",
                "default",
                "do",
                "echo",
                "else",
                "elseif",
                "empty",
                "enum",
                "extends",
                "false",
                "final",
                "finally",
                "fn",
                "for",
                "foreach",
                "function",
                "global",
                "if",
                "implements",
                "include",
                "instanceof",
                "interface",
                "isset",
                "match",
                "namespace",
                "new",
                "null",
                "or",
                "private",
                "protected",
                "public",
                "readonly",
                "require",
                "return",
                "static",
                "switch",
                "throw",
                "trait",
                "true",
                "try",
                "unset",
                "use",
                "var",
                "while",
                "yield",
            ])
            .line_comment("#")
            .name_characters("$")
    }

    /// Lua.
    pub fn lua() -> SyntaxLanguage {
        SyntaxLanguage::new("Lua")
            .keywords(&[
                "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto", "if", "in", "local",
                "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
            ])
            .block_comment("--[[", "]]")
            .line_comment("--")
            .string(StringRule::new("[[", "]]").raw().multiline())
            .string(StringRule::new("\"", "\""))
            .string(StringRule::new("'", "'"))
    }

    /// SQL (its words whatever their case).
    pub fn sql() -> SyntaxLanguage {
        SyntaxLanguage::new("SQL")
            .ignore_case()
            .keywords(&[
                "add",
                "all",
                "alter",
                "and",
                "as",
                "asc",
                "begin",
                "between",
                "by",
                "case",
                "check",
                "column",
                "commit",
                "constraint",
                "create",
                "cross",
                "database",
                "default",
                "delete",
                "desc",
                "distinct",
                "drop",
                "else",
                "end",
                "exists",
                "false",
                "foreign",
                "from",
                "full",
                "group",
                "having",
                "if",
                "in",
                "index",
                "inner",
                "insert",
                "into",
                "is",
                "join",
                "key",
                "left",
                "like",
                "limit",
                "not",
                "null",
                "offset",
                "on",
                "or",
                "order",
                "outer",
                "primary",
                "references",
                "right",
                "rollback",
                "select",
                "set",
                "table",
                "then",
                "transaction",
                "true",
                "union",
                "unique",
                "update",
                "values",
                "view",
                "when",
                "where",
                "with",
            ])
            .types(&[
                "bigint",
                "blob",
                "boolean",
                "char",
                "date",
                "datetime",
                "decimal",
                "double",
                "float",
                "int",
                "integer",
                "numeric",
                "real",
                "smallint",
                "text",
                "time",
                "timestamp",
                "varchar",
            ])
            .line_comment("--")
            .block_comment("/*", "*/")
            .string(StringRule::new("'", "'").multiline())
            .string(StringRule::new("\"", "\""))
    }

    /// JSON (and JSON with comments).
    pub fn json() -> SyntaxLanguage {
        SyntaxLanguage::new("JSON")
            .keywords(&["true", "false", "null"])
            .line_comment("//")
            .block_comment("/*", "*/")
            .string(StringRule::new("\"", "\""))
    }

    /// YAML.
    pub fn yaml() -> SyntaxLanguage {
        SyntaxLanguage::new("YAML")
            .keywords(&["true", "false", "null", "yes", "no", "on", "off", "~"])
            .line_comment("#")
            .string(StringRule::new("\"", "\""))
            .string(StringRule::new("'", "'").raw())
            .annotation("&")
            .annotation("*")
            .annotation("!")
            .name_characters("-")
    }

    /// TOML (and INI files, Java's properties).
    pub fn toml() -> SyntaxLanguage {
        SyntaxLanguage::new("TOML")
            .keywords(&["true", "false"])
            .line_comment("#")
            .string(StringRule::new("\"\"\"", "\"\"\"").multiline())
            .string(StringRule::new("'''", "'''").raw().multiline())
            .string(StringRule::new("\"", "\""))
            .string(StringRule::new("'", "'").raw())
            .annotation("[")
            .name_characters("-")
    }

    /// XML, HTML and SVG.
    pub fn xml() -> SyntaxLanguage {
        SyntaxLanguage::new("XML")
            .block_comment("<!--", "-->")
            .block_comment("<![CDATA[", "]]>")
            .string(StringRule::new("\"", "\"").raw().multiline())
            .string(StringRule::new("'", "'").raw().multiline())
            .annotation("</")
            .annotation("<?")
            .annotation("<!")
            .annotation("<")
            .name_characters("-:.")
    }

    /// CSS (and SCSS, Less).
    pub fn css() -> SyntaxLanguage {
        SyntaxLanguage::new("CSS")
            .keywords(&["important", "inherit", "initial", "none", "unset", "auto"])
            .line_comment("//")
            .block_comment("/*", "*/")
            .string(StringRule::new("\"", "\""))
            .string(StringRule::new("'", "'"))
            .annotation("@")
            .annotation("#")
            .annotation(".")
            .name_characters("-")
    }

    /// A Makefile.
    pub fn makefile() -> SyntaxLanguage {
        SyntaxLanguage::new("Makefile")
            .keywords(&[
                "ifeq", "ifneq", "ifdef", "ifndef", "else", "endif", "include", "define", "endef", "export",
                "override", ".PHONY",
            ])
            .line_comment("#")
            .annotation("$(")
            .name_characters("-.")
    }

    /// Every built-in language.
    pub fn built_in() -> Vec<SyntaxLanguage> {
        vec![
            SyntaxLanguage::rust(),
            SyntaxLanguage::kotlin(),
            SyntaxLanguage::java(),
            SyntaxLanguage::c(),
            SyntaxLanguage::cpp(),
            SyntaxLanguage::csharp(),
            SyntaxLanguage::javascript(),
            SyntaxLanguage::typescript(),
            SyntaxLanguage::python(),
            SyntaxLanguage::go(),
            SyntaxLanguage::swift(),
            SyntaxLanguage::dart(),
            SyntaxLanguage::shell(),
            SyntaxLanguage::ruby(),
            SyntaxLanguage::php(),
            SyntaxLanguage::lua(),
            SyntaxLanguage::sql(),
            SyntaxLanguage::json(),
            SyntaxLanguage::yaml(),
            SyntaxLanguage::toml(),
            SyntaxLanguage::xml(),
            SyntaxLanguage::css(),
            SyntaxLanguage::makefile(),
        ]
    }

    /// The built-in language of a file by its name (its extension, or its whole name: `Makefile`, `Dockerfile`,
    /// `CMakeLists.txt`); none for one of no language (a `.txt`, a log: plain text).
    pub fn for_file_name(name: &str) -> Option<SyntaxLanguage> {
        let file = name.rsplit(['/', '\\']).next().unwrap_or(name).to_ascii_lowercase();
        match file.as_str() {
            "makefile" | "gnumakefile" => return Some(SyntaxLanguage::makefile()),
            "dockerfile" | "containerfile" | "pkgbuild" | "apkbuild" | ".bashrc" | ".zshrc" | ".profile"
            | ".bash_profile" => return Some(SyntaxLanguage::shell()),
            "cmakelists.txt" => return Some(SyntaxLanguage::makefile()),
            "gemfile" | "rakefile" | "vagrantfile" | "podfile" => return Some(SyntaxLanguage::ruby()),
            _ => {}
        }
        let extension = file.rsplit_once('.').filter(|(stem, _)| !stem.is_empty())?.1;
        Some(match extension {
            "rs" => SyntaxLanguage::rust(),
            "kt" | "kts" | "kr" | "gradle" => SyntaxLanguage::kotlin(),
            "java" | "groovy" | "scala" => SyntaxLanguage::java(),
            "c" | "h" | "slang" | "glsl" | "hlsl" | "wgsl" | "frag" | "vert" | "comp" => SyntaxLanguage::c(),
            "cpp" | "cc" | "cxx" | "c++" | "hpp" | "hh" | "hxx" | "h++" | "ino" | "m" | "mm" => SyntaxLanguage::cpp(),
            "cs" => SyntaxLanguage::csharp(),
            "js" | "mjs" | "cjs" | "jsx" => SyntaxLanguage::javascript(),
            "ts" | "tsx" | "mts" | "cts" => SyntaxLanguage::typescript(),
            "py" | "pyw" | "pyi" => SyntaxLanguage::python(),
            "go" => SyntaxLanguage::go(),
            "swift" => SyntaxLanguage::swift(),
            "dart" => SyntaxLanguage::dart(),
            "sh" | "bash" | "zsh" | "ksh" | "fish" | "command" => SyntaxLanguage::shell(),
            "rb" | "gemspec" | "rake" => SyntaxLanguage::ruby(),
            "php" => SyntaxLanguage::php(),
            "lua" => SyntaxLanguage::lua(),
            "sql" => SyntaxLanguage::sql(),
            "json" | "jsonc" | "json5" | "jsonl" | "geojson" | "ipynb" | "webmanifest" => SyntaxLanguage::json(),
            "yaml" | "yml" => SyntaxLanguage::yaml(),
            "toml" | "ini" | "cfg" | "conf" | "properties" | "desktop" | "service" | "editorconfig" => {
                SyntaxLanguage::toml()
            }
            "xml" | "html" | "htm" | "xhtml" | "svg" | "xsd" | "xsl" | "xslt" | "plist" | "vue" | "kml" | "gpx"
            | "rss" | "xaml" | "csproj" | "iml" => SyntaxLanguage::xml(),
            "css" | "scss" | "sass" | "less" => SyntaxLanguage::css(),
            "mk" | "cmake" => SyntaxLanguage::makefile(),
            _ => return None,
        })
    }

    /// The built-in language a text's first line says (a script's `#!` line, an XML declaration).
    pub fn for_first_line(line: &str) -> Option<SyntaxLanguage> {
        let line = line.trim_start_matches('\u{feff}');
        if let Some(rest) = line.strip_prefix("#!") {
            let mut words = rest.split_whitespace();
            let mut program = words.next().unwrap_or("").rsplit('/').next().unwrap_or("").to_string();
            if program == "env" {
                program = words.find(|w| !w.starts_with('-')).unwrap_or("").to_string();
            }
            let program = program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
            return Some(match program {
                "python" | "pypy" => SyntaxLanguage::python(),
                "ruby" => SyntaxLanguage::ruby(),
                "node" | "deno" | "bun" => SyntaxLanguage::javascript(),
                "php" => SyntaxLanguage::php(),
                "lua" | "luajit" => SyntaxLanguage::lua(),
                _ => SyntaxLanguage::shell(),
            });
        }
        let lower = line.trim_start().to_ascii_lowercase();
        if lower.starts_with("<?xml") || lower.starts_with("<!doctype html") || lower.starts_with("<html") {
            return Some(SyntaxLanguage::xml());
        }
        None
    }

    fn is_name_char(&self, c: char) -> bool {
        c.is_alphanumeric() || c == '_' || self.name_characters.contains(c)
    }

    fn is_name_start(&self, c: char) -> bool {
        c.is_alphabetic() || c == '_' || (self.name_characters.contains(c) && c != '-' && c != '.' && c != ':')
    }

    fn class_of_word(&self, word: &str) -> TokenClass {
        let lower;
        let key = if self.ignore_case {
            lower = word.to_lowercase();
            lower.as_str()
        } else {
            word
        };
        if self.keywords.binary_search_by(|k| k.as_str().cmp(key)).is_ok() {
            TokenClass::Keyword
        } else if self.types.binary_search_by(|k| k.as_str().cmp(key)).is_ok()
            || (self.capitalized_types && word.chars().next().is_some_and(char::is_uppercase))
        {
            TokenClass::Type
        } else {
            TokenClass::Plain
        }
    }

    /// A row's tokens, what was open at the row before's end `state`, and what is open at its end. `ends_line`:
    /// whether its line ends with it (a string that doesn't go on over lines ends there; a long line's piece
    /// carries it on).
    pub fn highlight(&self, text: &str, state: HighlightState, ends_line: bool) -> (Vec<Token>, HighlightState) {
        let mut tokens = Vec::new();
        let mut state = state;
        let mut i = 0;
        // (where a comment's or a literal's opening was: its token starts there)
        let mut opened_at: Option<usize> = None;
        let bytes = text.as_bytes();
        let n = text.len();
        let push = |tokens: &mut Vec<Token>, start: usize, end: usize, class: TokenClass| {
            if end > start {
                tokens.push(Token { start, end, class });
            }
        };
        while i <= n {
            match state {
                HighlightState::BlockComment { rule, depth } => {
                    let (open, close) = &self.block_comments[rule as usize];
                    let start = opened_at.take().unwrap_or(i);
                    let mut depth = depth;
                    let mut end = None;
                    while i < n {
                        if text[i..].starts_with(close.as_str()) {
                            i += close.len();
                            if depth == 0 {
                                end = Some(i);
                                break;
                            }
                            depth -= 1;
                        } else if self.nested_comments && text[i..].starts_with(open.as_str()) {
                            i += open.len();
                            depth += 1;
                        } else {
                            i += next_char_len(text, i);
                        }
                    }
                    push(&mut tokens, start, i, TokenClass::Comment);
                    if end.is_some() {
                        state = HighlightState::Normal;
                        continue;
                    }
                    return (tokens, HighlightState::BlockComment { rule, depth });
                }
                HighlightState::String { rule } => {
                    let r = &self.strings[rule as usize];
                    let start = opened_at.take().unwrap_or(i);
                    let mut closed = false;
                    while i < n {
                        if let Some(e) = r.escape
                            && text[i..].starts_with(e)
                        {
                            i += e.len_utf8();
                            if i < n {
                                i += next_char_len(text, i);
                            }
                            continue;
                        }
                        if text[i..].starts_with(r.close.as_str()) {
                            i += r.close.len();
                            closed = true;
                            break;
                        }
                        i += next_char_len(text, i);
                    }
                    push(&mut tokens, start, i, TokenClass::String);
                    if closed {
                        state = HighlightState::Normal;
                        continue;
                    }
                    let goes_on = r.multiline || !ends_line;
                    return (tokens, if goes_on { HighlightState::String { rule } } else { HighlightState::Normal });
                }
                HighlightState::Normal => {}
            }
            if i >= n {
                break;
            }
            let rest = &text[i..];
            let c = rest.chars().next().unwrap_or(' ');
            if c.is_whitespace() {
                i += c.len_utf8();
                continue;
            }
            if self.line_comments.iter().any(|l| rest.starts_with(l.as_str())) {
                push(&mut tokens, i, n, TokenClass::Comment);
                return (tokens, HighlightState::Normal);
            }
            if let Some(rule) = self.block_comments.iter().position(|(o, _)| rest.starts_with(o.as_str())) {
                opened_at = Some(i);
                i += self.block_comments[rule].0.len();
                state = HighlightState::BlockComment { rule: rule as u8, depth: 0 };
                continue;
            }
            if let Some((rule, r)) = self.strings.iter().enumerate().find(|(_, r)| rest.starts_with(r.open.as_str())) {
                // (a name's letters aren't a literal's prefix: `bar"` isn't `r"`)
                let after_name = i > 0 && text[..i].chars().next_back().is_some_and(|p| self.is_name_char(p));
                let prefixed = r.open.chars().next().is_some_and(|f| f.is_alphabetic());
                if !(after_name && prefixed) {
                    if !r.short {
                        opened_at = Some(i);
                        i += r.open.len();
                        state = HighlightState::String { rule: rule as u8 };
                        continue;
                    }
                    if let Some(len) = short_literal(rest, r) {
                        push(&mut tokens, i, i + len, TokenClass::String);
                        i += len;
                        continue;
                    }
                }
            }
            if let Some(a) = self.annotations.iter().find(|a| rest.starts_with(a.as_str())) {
                let after = &rest[a.len()..];
                let name: usize = after
                    .char_indices()
                    .take_while(|(_, ch)| self.is_name_char(*ch) || *ch == '.' || *ch == ':')
                    .map(|(k, ch)| k + ch.len_utf8())
                    .last()
                    .unwrap_or(0);
                let starts_name = after.chars().next().is_some_and(|ch| self.is_name_start(ch));
                if name > 0 && starts_name {
                    push(&mut tokens, i, i + a.len() + name, TokenClass::Annotation);
                    i += a.len() + name;
                    continue;
                }
            }
            let dot_number =
                c == '.' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit) && (i == 0 || bytes[i - 1] != b'.');
            if self.numbers && (c.is_ascii_digit() || dot_number) {
                let after_name = i > 0 && text[..i].chars().next_back().is_some_and(|p| self.is_name_char(p));
                if !after_name {
                    let start = i;
                    let mut prev = ' ';
                    while i < n {
                        let ch = text[i..].chars().next().unwrap_or(' ');
                        let exponent_sign = (ch == '+' || ch == '-') && matches!(prev, 'e' | 'E' | 'p' | 'P');
                        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' || exponent_sign {
                            // (a range `0..9`, a method `1.toString()`: the dot ends the number)
                            if ch == '.' && !bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
                                break;
                            }
                            prev = ch;
                            i += ch.len_utf8();
                        } else {
                            break;
                        }
                    }
                    push(&mut tokens, start, i, TokenClass::Number);
                    continue;
                }
            }
            if self.is_name_start(c) {
                let start = i;
                while i < n {
                    let ch = text[i..].chars().next().unwrap_or(' ');
                    if self.is_name_char(ch) || (ch == '?' && self.keywords.iter().any(|k| k.ends_with('?'))) {
                        i += ch.len_utf8();
                    } else {
                        break;
                    }
                }
                let word = &text[start..i];
                let class = self.class_of_word(word);
                if class != TokenClass::Plain {
                    push(&mut tokens, start, i, class);
                }
                continue;
            }
            i += c.len_utf8();
        }
        (tokens, state)
    }
}

fn next_char_len(text: &str, i: usize) -> usize {
    text[i..].chars().next().map_or(1, char::len_utf8)
}

/// A character literal's length at the start of `text` (its opening there): one character or one escape, then its
/// closing; none where it isn't one (Rust's lifetime `'a`).
fn short_literal(text: &str, rule: &StringRule) -> Option<usize> {
    let mut i = rule.open.len();
    let rest = &text[i..];
    let c = rest.chars().next()?;
    if Some(c) == rule.escape {
        // (an escape: `\n`, `\'`, `\x7f`, `\u{1F600}`)
        i += c.len_utf8();
        i += text[i..].chars().next()?.len_utf8();
        let end = text[i..].find(rule.close.as_str())?;
        return (end <= 10).then(|| i + end + rule.close.len());
    }
    i += c.len_utf8();
    text[i..].starts_with(rule.close.as_str()).then(|| i + rule.close.len())
}
