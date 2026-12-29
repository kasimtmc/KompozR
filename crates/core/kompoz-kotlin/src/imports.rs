//! (stage 14 WPD) The JVM classes a file imports that the API has under another Rust name: Kotlin's `Locale` is
//! KompozR's text locale (`dev.kompozr.text.Locale`) unless the file imports `java.util.Locale`, as
//! in Kotlin, and the kt shims' `java.util.Locale` is `JavaLocale` (the index's [`TYPES`](crate::index::TYPES) says
//! so: ``Kotlin: `java.util.Locale` ``). An import naming such a class by its whole name (`import java.util.Locale`,
//! or `… as JLocale`) makes the file's name for it the Rust type's, before the file is parsed: its type
//! (`val l: Locale`), constructor (`Locale("he")`) and companion (`Locale.getDefault()`) are that type's.
//!
//! (stage 18 E) So are the classes of a KompozR package whose names another package has (`starred`: Vico's `Fill`
//! beside Compose's, Material 3's `WindowWidthSizeClass` beside window-core's), a wildcard import of the package naming them too: `import dev.kompozr.vico.*`. Without either
//! import the name is the other one.

use crate::diag::{Diagnostic, Diagnostics};
use crate::lexer::{StringPiece, Token, TokenKind};

/// The `java.lang` classes Kotlin/JVM sees without an import (`System.currentTimeMillis()`), whose Rust types are
/// named otherwise: a use of one's member (`System.` not after a `.`) is renamed as an import of it would rename
/// it, unless the file imports or declares another of that name (a class, or an enum's entry `System`, whose uses
/// are qualified: `ColorSource.System`).
const JAVA_LANG: &[&str] = &["System"];

/// (stage 20) The classes of `krate`'s package named otherwise in Rust because another package has their names: the
/// index's `type` records of a whole name of the package (`dev.kompozr.material3.WindowWidthSizeClass` →
/// `Material3WindowWidthSizeClass`, `dev.kompozr.vico.Fill` → `VicoFill`), which a wildcard import of the package
/// names by their own names, as Kotlin's does.
fn starred(krate: &str) -> Vec<&'static str> {
    let package = format!("{}.", crate::names::package_of(krate));
    crate::index::TYPES
        .iter()
        .filter_map(|(kotlin, _)| kotlin.strip_prefix(package.as_str()))
        .filter(|name| !name.contains('.'))
        .collect()
}

/// Renames, in `tokens`, the names of the JVM classes their imports name whose Rust types are named otherwise (and
/// of the `java.lang` ones, imported by themselves).
pub(crate) fn rename_imported_jvm_classes(tokens: &mut [Token], diags: &mut Diagnostics) {
    let Imports { mut renames, names, stars } = jvm_imports(tokens);
    for name in JAVA_LANG {
        let imported = renames.iter().any(|(n, _)| n == name);
        if imported || declared(tokens, name) {
            continue;
        }
        let Some(rust) = crate::index::rust_type(&format!("java.lang.{name}")) else { continue };
        for k in 0..tokens.len() {
            let member = k > 0 && (tokens[k - 1].is_op(".") || tokens[k - 1].is_op("?."));
            let used = tokens.get(k + 1).is_some_and(|t| t.is_op("."));
            if !member
                && used
                && matches!(tokens[k].kind, TokenKind::Ident { backticked: false })
                && tokens[k].text == *name
            {
                tokens[k].text = rust.to_string();
            }
        }
    }
    for &krate in &stars {
        for name in starred(krate) {
            // (an import by name, or the file's own class, comes before a wildcard's)
            if names.iter().any(|n| n == name) || declared(tokens, name) {
                continue;
            }
            let of = |krate| format!("{}.{name}", crate::names::package_of(krate));
            let Some(rust) = crate::index::rust_type(&of(krate)) else { continue };
            let other = crate::names::crates_of(name).find(|k| *k != krate && stars.contains(k));
            if let Some(other) = other {
                if let Some(used) = first_use(tokens, name) {
                    let (one, two) = (of(krate), of(other));
                    let text = format!("`{name}` is `{one}` or `{two}` here: import the one you mean by its name");
                    diags.push(Diagnostic::error(used, text));
                }
                continue;
            }
            renames.push((name.to_string(), rust));
        }
    }
    if !renames.is_empty() {
        rename(tokens, &renames);
    }
}

/// (stage 18) Guava's `ImmutableList`, as Media3's code (and Kotlin written from its Java) makes its lists of
/// effects, where the file imports it (`import com.google.common.collect.ImmutableList`) and doesn't declare one: a
/// read-only list, Kotlin's `List` — `ImmutableList.of(a, b)` is `listOf(a, b)` (`ImmutableList.of<Effect>(…)`
/// `listOf<Effect>(…)`), its type `ImmutableList<Effect>` `List<Effect>`.
pub(crate) fn guava_lists(tokens: &mut Vec<Token>) {
    const PATH: &[&str] = &["com", "google", "common", "collect", "ImmutableList"];
    // (by its name, not renamed: `import …ImmutableList as L` leaves `L` as written)
    let imported = (0..tokens.len()).any(|k| {
        tokens[k].is_word("import")
            && PATH.iter().enumerate().all(|(i, seg)| {
                tokens.get(k + 1 + 2 * i).is_some_and(|t| t.is_ident() && t.text == *seg)
                    && (i + 1 == PATH.len() || tokens.get(k + 2 + 2 * i).is_some_and(|t| t.is_op(".")))
            })
            && !tokens.get(k + PATH.len() * 2).is_some_and(|t| t.is_word("as") || t.is_op("."))
    });
    if !imported || declared(tokens, "ImmutableList") {
        return;
    }
    let mut k = 0;
    while k < tokens.len() {
        let member = k > 0 && (tokens[k - 1].is_op(".") || tokens[k - 1].is_op("?."));
        // (the import's own path, `….collect.ImmutableList`, is a member's: kept)
        if !member && tokens[k].kind == (TokenKind::Ident { backticked: false }) && tokens[k].text == "ImmutableList" {
            if tokens.get(k + 1).is_some_and(|t| t.is_op("."))
                && tokens.get(k + 2).is_some_and(|t| t.is_ident() && t.text == "of")
            {
                tokens[k].text = "listOf".to_string();
                tokens.drain(k + 1..k + 3);
            } else {
                tokens[k].text = "List".to_string();
            }
        }
        k += 1;
    }
}

/// (stage 20) The imports of a nested class Rust names as its own name (`import dev.kompozr.ui.UiMediaScope.Posture`,
/// Compose's `import androidx.compose.ui.UiMediaScope.Posture`; `… as P`): the file's name of it is the nested one
/// (`UiMediaScope.Posture`), as Kotlin's import makes it, before a name the prelude has as another type
/// (material3-adaptive's `Posture`) — unless the file declares a class of that name.
pub(crate) fn nested_class_imports(tokens: &mut Vec<Token>) {
    let mut nested: Vec<(String, Vec<String>)> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if !tokens[i].is_word("import") {
            i += 1;
            continue;
        }
        let mut path: Vec<String> = Vec::new();
        let mut j = i + 1;
        while let Some(t) = tokens.get(j).filter(|t| t.is_ident()) {
            path.push(t.text.clone());
            j += 1;
            if tokens.get(j).is_some_and(|t| t.is_op(".")) && tokens.get(j + 1).is_some_and(|t| t.is_ident()) {
                j += 1;
            } else {
                break;
            }
        }
        let alias = (tokens.get(j).is_some_and(|t| t.is_word("as")))
            .then(|| tokens.get(j + 1).filter(|t| t.is_ident()).map(|t| t.text.clone()))
            .flatten();
        let segs: Vec<&str> = path.iter().map(String::as_str).collect();
        if let Some((krate, _, at)) = crate::names::import_target(&segs)
            && segs.len() > at + 1
            && segs[at..].iter().all(|s| s.starts_with(|c: char| c.is_ascii_uppercase()))
        {
            let kotlin = segs[at..].join(".");
            if crate::index::rust_type(&kotlin).is_some() && crate::index::type_crate(&kotlin) == Some(krate) {
                let name = alias.unwrap_or_else(|| segs[segs.len() - 1].to_string());
                nested.push((name, segs[at..].iter().map(|s| s.to_string()).collect()));
            }
        }
        i = j.max(i + 1);
    }
    nested.retain(|(name, _)| !declared(tokens, name));
    if !nested.is_empty() {
        qualify(tokens, &nested);
    }
}

/// Writes each of `nested`'s names in `tokens` (not a member's, not an import's) as its nested name's path.
fn qualify(tokens: &mut Vec<Token>, nested: &[(String, Vec<String>)]) {
    let mut out: Vec<Token> = Vec::with_capacity(tokens.len());
    let mut in_import = false;
    for (k, mut t) in std::mem::take(tokens).into_iter().enumerate() {
        if t.kind == TokenKind::Newline {
            in_import = false;
        } else if t.is_word("import") && (k == 0 || out.last().is_some_and(|p| p.kind == TokenKind::Newline)) {
            in_import = true;
        }
        let member = out.last().is_some_and(|p| p.is_op(".") || p.is_op("?."));
        if let TokenKind::String { pieces, .. } = &mut t.kind {
            for piece in pieces.iter_mut() {
                if let StringPiece::Expr { tokens, .. } = piece {
                    qualify(tokens, nested);
                }
            }
        }
        let found = (!in_import && !member && t.kind == (TokenKind::Ident { backticked: false }))
            .then(|| nested.iter().find(|(name, _)| *name == t.text))
            .flatten();
        let Some((_, path)) = found else {
            out.push(t);
            continue;
        };
        for (n, seg) in path.iter().enumerate() {
            if n > 0 {
                out.push(Token { kind: TokenKind::Op, text: ".".to_string(), loc: t.loc, space_before: false });
            }
            out.push(Token {
                kind: t.kind.clone(),
                text: seg.clone(),
                loc: t.loc,
                space_before: n == 0 && t.space_before,
            });
        }
    }
    *tokens = out;
}

/// Whether the file declares a class of that name.
fn declared(tokens: &[Token], name: &str) -> bool {
    let words = ["class", "object", "interface", "typealias"];
    tokens.windows(2).any(|w| words.iter().any(|word| w[0].is_word(word)) && w[1].text == name)
}

/// Where `name` is first used, not as a member's.
fn first_use(tokens: &[Token], name: &str) -> Option<crate::pos::Loc> {
    tokens.iter().enumerate().find_map(|(k, t)| {
        if let TokenKind::String { pieces, .. } = &t.kind {
            return pieces.iter().find_map(|p| match p {
                StringPiece::Expr { tokens, .. } => first_use(tokens, name),
                _ => None,
            });
        }
        let member = k > 0 && (tokens[k - 1].is_op(".") || tokens[k - 1].is_op("?."));
        (!member && t.kind == (TokenKind::Ident { backticked: false }) && t.text == name).then_some(t.loc)
    })
}

/// What a file's imports say.
struct Imports {
    /// (the file's name of the class, the Rust type) of each import of a class named otherwise in Rust.
    renames: Vec<(String, &'static str)>,
    /// Every name imported.
    names: Vec<String>,
    /// The crates whose packages are imported whole.
    stars: Vec<&'static str>,
}

fn jvm_imports(tokens: &[Token]) -> Imports {
    let (mut renames, mut names, mut stars) = (Vec::new(), Vec::new(), Vec::new());
    let mut i = 0;
    while i < tokens.len() {
        if !tokens[i].is_word("import") {
            i += 1;
            continue;
        }
        let mut path: Vec<&str> = Vec::new();
        let mut j = i + 1;
        while let Some(t) = tokens.get(j).filter(|t| t.is_ident()) {
            path.push(&t.text);
            j += 1;
            if tokens.get(j).is_some_and(|t| t.is_op(".")) && tokens.get(j + 1).is_some_and(|t| t.is_ident()) {
                j += 1;
            } else {
                break;
            }
        }
        let alias = (tokens.get(j).is_some_and(|t| t.is_word("as")))
            .then(|| tokens.get(j + 1).filter(|t| t.is_ident()).map(|t| t.text.clone()))
            .flatten();
        if tokens.get(j).is_some_and(|t| t.is_op(".")) && tokens.get(j + 1).is_some_and(|t| t.is_op("*")) {
            // ((stage 20 K2) an original library's package its crate answers is that crate's, `io.ktor.http.*`)
            let package = path.join(".");
            stars.extend(crate::names::crate_of(&package).or_else(|| crate::names::answered_crate(&package)));
        } else if let Some(last) = path.last() {
            let name = alias.unwrap_or_else(|| last.to_string());
            names.push(name.clone());
            if path.len() > 1
                && let Some(rust) = crate::index::rust_type(&path.join("."))
                && name != rust
            {
                renames.push((name, rust));
            }
        }
        i = j.max(i + 1);
    }
    Imports { renames, names, stars }
}

fn rename(tokens: &mut [Token], renames: &[(String, &'static str)]) {
    for k in 0..tokens.len() {
        // (a member of another value of that name, `x.Locale`, isn't the class)
        let member = k > 0 && (tokens[k - 1].is_op(".") || tokens[k - 1].is_op("?."));
        let t = &mut tokens[k];
        match &mut t.kind {
            TokenKind::Ident { backticked: false } if !member => {
                if let Some((_, rust)) = renames.iter().find(|(name, _)| *name == t.text) {
                    t.text = rust.to_string();
                }
            }
            TokenKind::String { pieces, .. } => {
                for piece in pieces {
                    match piece {
                        StringPiece::Expr { tokens, .. } => rename(tokens, renames),
                        StringPiece::Name { name, backticked: false, .. } => {
                            if let Some((_, rust)) = renames.iter().find(|(n, _)| n == name) {
                                *name = rust.to_string();
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pos::Pos;

    fn renamed(text: &str) -> Vec<String> {
        let mut tokens = crate::lexer::lex(text, Pos::start(1, 1), &mut Diagnostics::default());
        rename_imported_jvm_classes(&mut tokens, &mut Diagnostics::default());
        tokens.iter().filter(|t| t.is_ident()).map(|t| t.text.clone()).collect()
    }

    #[test]
    fn guavas_immutable_list_is_a_list() {
        let words = |text: &str| {
            let mut tokens = crate::lexer::lex(text, Pos::start(1, 1), &mut Diagnostics::default());
            guava_lists(&mut tokens);
            tokens.iter().filter(|t| !t.text.is_empty()).map(|t| t.text.clone()).collect::<Vec<_>>().join(" ")
        };
        let import = "import com.google.common.collect.ImmutableList\n";
        assert!(
            words(&format!("{import}val l: ImmutableList<Effect> = ImmutableList.of(a, b)"))
                .ends_with("val l : List < Effect > = listOf ( a , b )")
        );
        assert!(
            words(&format!("{import}val l = ImmutableList.of<Effect>()")).ends_with("val l = listOf < Effect > ( )")
        );
        // (the import kept; another's member, the file's own class, no import: as written)
        assert!(words(&format!("{import}val l = x")).contains("collect . ImmutableList"));
        assert!(words(&format!("{import}val l = x.ImmutableList.of(a)")).ends_with("x . ImmutableList . of ( a )"));
        assert!(
            words(&format!("{import}class ImmutableList\nval l = ImmutableList.of(a)"))
                .ends_with("ImmutableList . of ( a )")
        );
        assert!(words("val l = ImmutableList.of(a)").ends_with("ImmutableList . of ( a )"));
    }

    #[test]
    fn vicos_fill_by_its_import() {
        let last = |text: &str| renamed(text).pop().unwrap();
        assert_eq!(last("val f = Fill"), "Fill");
        assert_eq!(last("import dev.kompozr.vico.Fill\nval f = Fill"), "VicoFill");
        assert_eq!(last("import dev.kompozr.vico.Fill as Paint\nval f = Paint"), "VicoFill");
        assert_eq!(last("import dev.kompozr.vico.*\nval f = Fill"), "VicoFill");
        assert_eq!(last("import dev.kompozr.vico.*\nval f = Insets"), "VicoInsets");
        // (Vico's `Interaction` by its import; Compose's without one)
        assert_eq!(last("val i = Interaction"), "Interaction");
        assert_eq!(last("import dev.kompozr.vico.Interaction\nval i = Interaction"), "CartesianMarkerInteraction");
        // (the import by name, the file's own class)
        assert_eq!(last("import dev.kompozr.vico.*\nimport dev.kompozr.graphics.Fill\nval f = Fill"), "Fill");
        assert_eq!(last("import dev.kompozr.vico.*\nclass Fill\nval f = Fill"), "Fill");
        let errors = |text: &str| {
            let mut diags = Diagnostics::default();
            let mut tokens = crate::lexer::lex(text, Pos::start(1, 1), &mut diags);
            rename_imported_jvm_classes(&mut tokens, &mut diags);
            diags.list.iter().map(|d| d.message.clone()).collect::<Vec<_>>()
        };
        let both = "import dev.kompozr.graphics.*\nimport dev.kompozr.vico.*\n";
        let (one, two) = ("`dev.kompozr.vico.Fill`", "`dev.kompozr.graphics.Fill`");
        assert_eq!(
            errors(&format!("{both}val f = Fill")),
            [format!("`Fill` is {one} or {two} here: import the one you mean by its name")]
        );
        assert!(errors(&format!("{both}val f = PageSize.Fill")).is_empty());
        assert!(errors(&format!("{both}import dev.kompozr.vico.Fill\nval f = Fill")).is_empty());
    }

    #[test]
    fn javas_locale_by_its_import_only() {
        assert_eq!(
            renamed("import java.util.Locale\nval l: Locale = Locale.getDefault()\nval c = x.Locale"),
            [
                "import",
                "java",
                "util",
                "Locale",
                "val",
                "l",
                "JavaLocale",
                "JavaLocale",
                "getDefault",
                "val",
                "c",
                "x",
                "Locale"
            ]
        );
        assert_eq!(renamed("val l = Locale(\"he\")"), ["val", "l", "Locale"]);
        assert_eq!(
            renamed("import dev.kompozr.text.Locale\nval l = Locale.current"),
            ["import", "dev", "kompozr", "text", "Locale", "val", "l", "Locale", "current"]
        );
        let aliased = renamed("import java.util.Locale as JLocale\nval l = JLocale(\"he\")");
        assert_eq!(aliased[aliased.len() - 1], "JavaLocale");
        // (in a string template's expression too)
        let mut tokens = crate::lexer::lex(
            "import java.util.Locale\nval s = \"${Locale.getDefault()}\"",
            Pos::start(1, 1),
            &mut Diagnostics::default(),
        );
        rename_imported_jvm_classes(&mut tokens, &mut Diagnostics::default());
        let template = tokens.iter().find_map(|t| match &t.kind {
            TokenKind::String { pieces, .. } => pieces.iter().find_map(|p| match p {
                StringPiece::Expr { tokens, .. } => Some(tokens[0].text.clone()),
                _ => None,
            }),
            _ => None,
        });
        assert_eq!(template.as_deref(), Some("JavaLocale"));
    }
}
