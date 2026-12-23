//! (stage 20 WP-IDX) The names of libraries the crate doesn't have, and of libraries a feature of the umbrella
//! gates.
//!
//! The index is the fragments of the libraries the crate depends on (see [`crate::index`]): a name of another of
//! the umbrella's libraries is in its catalog only, and its use is an error saying what to add —
//! "`VideoPlayerSurface` needs the `media` library (feature `media` of `kompoz`)" — where rustc would say only that
//! the name isn't found. Which dependencies there are is cargo's resolve with every feature on; whether a feature is
//! on is rustc's to know: a name only gated libraries have is used beside a call of the umbrella's marker of its
//! feature (`::kompoz::__kompoz_feature_media!("VideoPlayerSurface");`), nothing where the feature is on, the same
//! error where it is off.
//!
//! Material's icons are a table, not items of the index: an icon of a theme a feature of its own has
//! (`Icons.Outlined.Search`, `icons-outlined`; `Icons.Filled.Alarm`, `icons-filled`, where the core set's filled
//! icons are the `icons` library's) is used beside the theme feature's marker
//! (`::kompoz::__kompoz_feature_icons_outlined!("Icons.Outlined.Search");`), from the umbrella's `icon-theme` and
//! `icon-core` records.
//!
//! What is read: the names of the text as written (not a member's after `.`, not an import's: those are the
//! imports' check), each once, that the text and its crate don't declare.

use crate::diag::{Diagnostic, Diagnostics};
use crate::lexer::{StringPiece, Token, TokenKind};
use crate::pos::{Loc, SpanMap};
use proc_macro2::{Ident, TokenStream};
use quote::quote_spanned;
use std::collections::BTreeSet;

/// The errors of the names of libraries the crate hasn't; the markers of the names of gated libraries (through the
/// umbrella `umbrella`: none without it, rustc's error then).
pub(crate) fn check(
    tokens: &[Token],
    declared: &dyn Fn(&str) -> bool,
    umbrella: Option<&TokenStream>,
    spans: &dyn SpanMap,
    diags: &mut Diagnostics,
) -> TokenStream {
    let mut own = BTreeSet::new();
    declared_in(tokens, &mut own);
    let mut seen = BTreeSet::new();
    let mut markers = TokenStream::new();
    let mut uses = Vec::new();
    names_in(tokens, &mut uses);
    for (name, loc) in uses {
        if own.contains(name.as_str()) || declared(&name) || !seen.insert(name.clone()) {
            continue;
        }
        // (a name only absent libraries' packages have is theirs, though the index knows it otherwise: `Text`, a
        // variant of the core's — `KeyboardType.Text` — and Material 3's composable)
        // (an icon's name is never used bare — `Icons.Filled.List`, a member —: a bare `List` is Kotlin's)
        let icon = |library: &str| library == "icons" && name != "Icons";
        // (a name Kotlin imports by default — `Unit`, `Map` — is Kotlin's as written, though a library has an item
        // of that name: kompoz-media-engine's `Unit` and `Map` are reached through their package's import only)
        let kotlins = KOTLIN_DEFAULT_NAMES.binary_search(&name.as_str()).is_ok();
        let absent = crate::index::absent_library(&name).filter(|l| !icon(l.library) && !kotlins);
        if crate::names::known(&name) && absent.is_none() {
            let feature = crate::index::gated_feature(&name).filter(|f| !(f.starts_with("icons") && name != "Icons"));
            if let (Some(umbrella), Some(feature)) = (umbrella, feature) {
                let span = spans.span_of(loc);
                let marker = Ident::new(&format!("__kompoz_feature_{}", feature.replace('-', "_")), span);
                let umbrella = crate::codegen::respan(umbrella.clone(), span);
                markers.extend(quote_spanned!(span=> #umbrella::#marker!(#name);));
            }
        } else if let Some(lib) = absent {
            let mut d = Diagnostic::error(loc, crate::index::needs(&name, lib));
            if lib.feature != "-" {
                d = d.note(format!("enable it: `kompoz = {{ …, features = [\"{}\"] }}`", lib.feature), None);
            }
            diags.push(d);
        }
    }
    // (a Material icon: its theme's feature's marker — `Icons.Outlined.Search`, `icons-outlined`'s —, the `icons`
    // library's for the core set's filled icons; not where the text or the crate has an `Icons` of its own)
    if let Some(umbrella) = umbrella
        && !own.contains("Icons")
        && !declared("Icons")
    {
        let mut icons = Vec::new();
        icons_in(tokens, &mut icons);
        let mut seen = BTreeSet::new();
        for (theme, name, loc) in icons {
            let Some(feature) = crate::index::icon_feature(&theme, &name) else { continue };
            let written = format!("Icons.{theme}.{name}");
            if !seen.insert(written.clone()) {
                continue;
            }
            let span = spans.span_of(loc);
            let marker = Ident::new(&format!("__kompoz_feature_{}", feature.replace('-', "_")), span);
            let umbrella = crate::codegen::respan(umbrella.clone(), span);
            markers.extend(quote_spanned!(span=> #umbrella::#marker!(#written);));
        }
    }
    markers
}

/// The names Kotlin imports into every file (`kotlin.*`, `kotlin.collections.*`, `kotlin.ranges.*`, …) that a
/// text uses bare as Kotlin's own; sorted for the search.
const KOTLIN_DEFAULT_NAMES: &[&str] = &[
    "Annotation",
    "Any",
    "Array",
    "ArrayList",
    "Boolean",
    "Byte",
    "Char",
    "CharRange",
    "CharSequence",
    "Collection",
    "Comparable",
    "Comparator",
    "Deprecated",
    "Double",
    "Enum",
    "Error",
    "Exception",
    "Float",
    "Function",
    "HashMap",
    "HashSet",
    "IllegalArgumentException",
    "IllegalStateException",
    "Int",
    "IntRange",
    "Iterable",
    "Iterator",
    "Lazy",
    "LinkedHashMap",
    "LinkedHashSet",
    "List",
    "Long",
    "LongRange",
    "Map",
    "MutableCollection",
    "MutableIterable",
    "MutableList",
    "MutableMap",
    "MutableSet",
    "Nothing",
    "Number",
    "Pair",
    "Regex",
    "Result",
    "Sequence",
    "Set",
    "Short",
    "String",
    "Suppress",
    "Throwable",
    "Triple",
    "UByte",
    "UInt",
    "ULong",
    "UShort",
    "Unit",
];

/// The Material icons the text names: `Icons.<theme>.<name>` and `Icons.AutoMirrored.<theme>.<name>` — (theme as
/// written after `Icons.`, name, where from `Icons` to the name) —, `Icons` not a member's (`x.Icons`), not in an
/// `import` or `package` line; a string template's too.
fn icons_in(tokens: &[Token], out: &mut Vec<(String, String, Loc)>) {
    const THEMES: &[&str] = &["Filled", "Outlined", "Rounded", "Sharp", "TwoTone", "Default"];
    let mut header = false;
    let dot = |k: usize| tokens.get(k).is_some_and(|t| t.is_op("."));
    let word = |k: usize| tokens.get(k).filter(|t| t.kind == (TokenKind::Ident { backticked: false }));
    for k in 0..tokens.len() {
        let t = &tokens[k];
        if k == 0 || tokens[k - 1].kind == TokenKind::Newline {
            header = t.is_word("import") || t.is_word("package");
        }
        if header {
            continue;
        }
        if let TokenKind::String { pieces, .. } = &t.kind {
            for p in pieces {
                if let StringPiece::Expr { tokens, .. } = p {
                    icons_in(tokens, out);
                }
            }
            continue;
        }
        let member = k > 0 && [".", "?.", "::"].iter().any(|op| tokens[k - 1].is_op(op));
        if !t.is_word("Icons") || member || !dot(k + 1) {
            continue;
        }
        let (theme, at) = match word(k + 2) {
            Some(m) if m.text == "AutoMirrored" && dot(k + 3) => match word(k + 4) {
                Some(th) if THEMES.contains(&th.text.as_str()) => (format!("AutoMirrored.{}", th.text), k + 5),
                _ => continue,
            },
            Some(th) if THEMES.contains(&th.text.as_str()) => (th.text.clone(), k + 3),
            _ => continue,
        };
        if let (true, Some(name)) = (dot(at), word(at + 1)) {
            out.push((theme, name.text.clone(), t.loc.to(name.loc)));
        }
    }
}

/// The names the text declares: functions, values, classes, parameters (`x: T`), lambdas' parameters (`x ->`).
fn declared_in(tokens: &[Token], out: &mut BTreeSet<String>) {
    const DECLARING: &[&str] = &["fun", "val", "var", "class", "object", "interface", "typealias"];
    for k in 0..tokens.len() {
        let t = &tokens[k];
        if !t.is_ident() {
            continue;
        }
        let after_keyword = k > 0 && DECLARING.iter().any(|w| tokens[k - 1].is_word(w));
        let param = tokens.get(k + 1).is_some_and(|n| n.is_op(":"))
            && k > 0
            && (tokens[k - 1].is_op("(") || tokens[k - 1].is_op(",") || tokens[k - 1].kind == TokenKind::Newline);
        let lambda_param = tokens.get(k + 1).is_some_and(|n| n.is_op("->") || n.is_op(","));
        // (a destructuring's last name: `val (first, second) = …`, `{ (key, value) -> … }`)
        let destructured = tokens.get(k + 1).is_some_and(|n| n.is_op(")"))
            && k > 0
            && tokens[k - 1].is_op(",")
            && tokens.get(k + 2).is_some_and(|n| n.is_op("=") || n.is_op("->") || n.is_op(":"));
        if after_keyword || param || lambda_param || destructured {
            out.insert(t.text.clone());
        }
    }
}

/// The names the text uses: not a member's (after `.`, `?.`, `::`), not in an `import` or `package` line; a string
/// template's too.
fn names_in(tokens: &[Token], out: &mut Vec<(String, Loc)>) {
    let mut header = false;
    for k in 0..tokens.len() {
        let t = &tokens[k];
        if k == 0 || tokens[k - 1].kind == TokenKind::Newline {
            header = t.is_word("import") || t.is_word("package");
        }
        if header {
            continue;
        }
        if let TokenKind::String { pieces, .. } = &t.kind {
            for p in pieces {
                if let StringPiece::Expr { tokens, .. } = p {
                    names_in(tokens, out);
                }
            }
            continue;
        }
        if t.kind != (TokenKind::Ident { backticked: false }) {
            continue;
        }
        let member = k > 0 && [".", "?.", "::"].iter().any(|op| tokens[k - 1].is_op(op));
        // (a named argument's label, `containerColor = …`: the callee's parameter, not a name in scope)
        let label = tokens.get(k + 1).is_some_and(|n| n.is_op("="))
            && k > 0
            && (tokens[k - 1].is_op("(") || tokens[k - 1].is_op(",") || tokens[k - 1].kind == TokenKind::Newline);
        // (Kotlin's own infix functions: `10 downTo 0 step 2`, `a to b`)
        const INFIX: &[&str] =
            &["step", "until", "downTo", "to", "and", "or", "xor", "shl", "shr", "ushr", "rangeTo", "rangeUntil"];
        let infix = INFIX.contains(&t.text.as_str()) && k > 0 && !tokens[k - 1].is_op("(") && !tokens[k - 1].is_op(",");
        // (Kotlin's own names: a property accessor's backing `field` — the tray library has a function `field` —, a
        // lambda's `it`)
        let kotlins = matches!(t.text.as_str(), "field" | "it");
        if !member && !label && !infix && !kotlins {
            out.push((t.text.clone(), t.loc));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::index::{Index, Library};

    /// An index of two libraries' fragments, and the umbrella's table: `ui`'s crate is there, the `media`
    /// library's isn't, `extras` is gated.
    fn index() -> Index {
        let mut ix = Index::default();
        ix.add(
            "kompoz-kotlin-index 1\ncrate\tkompoz_ui\n\
             item\tModifier\tModifier\tValue\t\t\t\tNone\tModifier\tREACHABLE\npackage\tModifier\n",
            false,
        )
        .unwrap();
        ix.add(
            "kompoz-kotlin-index 1\ncrate\tkompoz_extras\n\
             item\tSparkle\tSparkle\tFunction\t\t\t\tNone\t()\tKOMPOZABLE|REACHABLE\npackage\tSparkle\n\
             item\tfield\tfield\tFunction\t\t\t\tNone\t()\tREACHABLE\npackage\tfield\n",
            false,
        )
        .unwrap();
        ix.add(
            "kompoz-umbrella-index 1\ncrate\tkompoz\n\
             library\tkompoz_ui\tcore\t-\t0\nlibrary\tkompoz_media_player\tmedia\tmedia\t0\n\
             library\tkompoz_extras\textras\textras\t1\nlibrary\tkompoz_material_icons_core\ticons\ticons\t1\n\
             catalog\tModifier\tkompoz_ui\ncatalog\tVideoPlayerSurface\tkompoz_media_player\ncatalog\tSparkle\tkompoz_extras\n\
             catalog\tUnit\tkompoz_media_player\ncatalog\tMap\tkompoz_media_player\n\
             icon-theme\tFilled\ticons-filled\t1\nicon-theme\tOutlined\ticons-outlined\t0\n\
             icon-core\tAutoMirrored.Filled\tArrowBack\nicon-core\tFilled\tAdd\n",
            true,
        )
        .unwrap();
        ix.settle();
        ix
    }

    #[test]
    fn a_fragment_reads() {
        let ix = index();
        assert_eq!(ix.crates, ["kompoz_extras", "kompoz_ui"]);
        assert_eq!(ix.items.len(), 3);
        assert_eq!(ix.items[0].kotlin, "Modifier");
        assert_eq!(ix.items[1].flags, crate::index::flags::KOMPOZABLE | crate::index::flags::REACHABLE);
        assert_eq!(
            ix.libraries[2],
            Library { krate: "kompoz_media_player", library: "media", feature: "media", gated: false }
        );
        let mut bad = Index::default();
        assert!(bad.add("kompoz-kotlin-index 2\ncrate\tx\n", false).unwrap_err().contains("another version"));
        assert!(bad.add("kompoz-kotlin-index 1\ncrate\tx\nitem\tA\n", false).unwrap_err().contains("line 3"));
        assert!(bad.add("kompoz-kotlin-index 1\ncrate\tx\nwhat\tA\n", false).unwrap_err().contains("unknown record"));
    }

    fn translate(text: &str, umbrella: bool) -> crate::Translation {
        let ix: &'static Index = Box::leak(Box::new(index()));
        let mut opts = crate::Options::default();
        if umbrella {
            opts.paths = crate::Paths::umbrella(&proc_macro2::Ident::new("kompoz", proc_macro2::Span::call_site()));
        }
        crate::index::with_index(ix, || {
            crate::translate(text, crate::Pos::start(1, 1), &crate::OneSpan::default(), &opts)
        })
    }

    fn messages(t: &crate::Translation) -> Vec<String> {
        t.diagnostics.iter().map(|d| format!("{}:{}: {}", d.loc.start.line, d.loc.start.column, d.message)).collect()
    }

    #[test]
    fn a_name_of_a_library_the_crate_hasnt() {
        let t = translate("@Kompozable fun A() {\n    VideoPlayerSurface()\n    VideoPlayerSurface()\n}", false);
        assert_eq!(
            messages(&t),
            ["2:5: `VideoPlayerSurface` needs the `media` library (feature `media` of `kompoz`)"],
            "once, at its first use"
        );
        assert!(t.diagnostics[0].notes.iter().any(|n| n.message.contains("features = [\"media\"]")));
        // (the crate's own `VideoPlayerSurface`, a parameter, a member of that name: not the library's)
        let own =
            translate("@Kompozable fun VideoPlayerSurface() {}\n@Kompozable fun B() { VideoPlayerSurface() }", false);
        assert!(!messages(&own).iter().any(|m| m.contains("needs")), "{:?}", messages(&own));
        let param = translate("fun c(VideoPlayerSurface: Int) = VideoPlayerSurface + 1", false);
        assert!(!messages(&param).iter().any(|m| m.contains("needs")), "{:?}", messages(&param));
        let member = translate("fun d(x: Modifier) = x.VideoPlayerSurface", false);
        assert!(!messages(&member).iter().any(|m| m.contains("needs")), "{:?}", messages(&member));
    }

    /// (Konrul, 0.4.0: `LaunchedEffect(Unit)` said "`Unit` needs the `media` library": kompoz-media-engine has a
    /// `Unit` of its own) A name Kotlin imports by default is Kotlin's.
    #[test]
    fn kotlins_own_names_are_never_an_absent_librarys() {
        let t = translate(
            "@Kompozable fun A() {\n    LaunchedEffect(Unit) {}\n    val m: Map<String, Int> = mapOf()\n}",
            false,
        );
        assert!(!messages(&t).iter().any(|m| m.contains("needs")), "{:?}", messages(&t));
        assert!(super::KOTLIN_DEFAULT_NAMES.is_sorted(), "sorted for the binary search");
    }

    #[test]
    fn an_import_of_a_library_the_crate_hasnt() {
        let t = translate("import dev.kompozr.media.player.VideoPlayerSurface\nfun a() {}", false);
        assert_eq!(
            messages(&t),
            [
                "1:1: `import dev.kompozr.media.player.VideoPlayerSurface`: `dev.kompozr.media.player` needs the `media` \
              library (feature `media` of `kompoz`)"
            ]
        );
        // ((stage 20) the old root's import: its warning names the library's package, then the same error)
        let t = translate("import plyg.kompozr.media.player.VideoPlayerSurface\nfun a() {}", false);
        assert_eq!(
            messages(&t),
            [
                "1:1: `plyg.kompozr.media.player` is now `dev.kompozr.media.player` (`plyg.kompozr` imports are \
                 deprecated and removed in a later release): use `import dev.kompozr.media.player.VideoPlayerSurface`",
                "1:1: `import dev.kompozr.media.player.VideoPlayerSurface`: `dev.kompozr.media.player` needs the `media` \
              library (feature `media` of `kompoz`)"
            ]
        );
    }

    #[test]
    fn a_gated_librarys_name_calls_its_marker() {
        let t = translate("@Kompozable fun A() {\n    Sparkle()\n    Sparkle()\n}", true);
        let text = t.tokens.to_string();
        assert_eq!(text.matches("__kompoz_feature_extras").count(), 1, "{text}");
        assert!(text.contains(":: kompoz :: __kompoz_feature_extras ! (\"Sparkle\") ;"), "{text}");
        // (not without the umbrella: rustc says what is missing)
        assert!(!translate("@Kompozable fun A() { Sparkle() }", false).tokens.to_string().contains("__kompoz_feature"));
        // (a core name: none)
        assert!(!translate("val m = Modifier", true).tokens.to_string().contains("__kompoz_feature"));
    }

    fn markers(text: &str) -> Vec<String> {
        let out = translate(text, true).tokens.to_string();
        out.split(';')
            .filter(|s| s.contains("__kompoz_feature_icons"))
            .map(|s| s.trim().replace(":: kompoz :: ", "").replace(" ! ", "!"))
            .collect()
    }

    #[test]
    fn an_icon_of_a_themes_feature_calls_its_marker() {
        assert_eq!(
            markers(
                "val a = Icons.Outlined.Search\nval b = Icons.Outlined.Search\nval c = Icons.AutoMirrored.Outlined.Send"
            ),
            [
                "__kompoz_feature_icons_outlined!(\"Icons.Outlined.Search\")",
                "__kompoz_feature_icons_outlined!(\"Icons.AutoMirrored.Outlined.Send\")"
            ],
            "once a name"
        );
        // (the core set's filled icons are the `icons` library's; the rest `icons-filled`'s, `Default` is `Filled`)
        assert_eq!(
            markers(
                "val a = Icons.Filled.Add\nval b = Icons.AutoMirrored.Filled.ArrowBack\nval c = Icons.Default.Alarm\n\
                 val d = \"${Icons.Filled.Alarm}\""
            ),
            [
                "__kompoz_feature_icons!(\"Icons.Filled.Add\")",
                "__kompoz_feature_icons!(\"Icons.AutoMirrored.Filled.ArrowBack\")",
                "__kompoz_feature_icons_filled!(\"Icons.Default.Alarm\")",
                "__kompoz_feature_icons_filled!(\"Icons.Filled.Alarm\")"
            ]
        );
        // (a theme the table hasn't: none)
        assert!(markers("val a = Icons.Rounded.Search").is_empty());
    }

    #[test]
    fn names_that_only_look_like_icons_call_no_marker() {
        // (Kotlin's `List`, a core icon's name too; a member `Icons`; the file's own `Icons`; an import)
        for text in [
            "val l = List(3) { it }\nval m = listOf(Search)",
            "fun f(x: Holder) = x.Icons.Outlined.Search",
            "object Icons { object Outlined { val Search = 1 } }\nval s = Icons.Outlined.Search",
            "import androidx.compose.material.icons.outlined.Search\nfun f() {}",
        ] {
            assert!(markers(text).is_empty(), "{text}: {:?}", markers(text));
        }
        // (Kotlin's backing `field`, a gated library's catalog name too: no marker)
        let field = translate("var n: Int = 0\n    set(value) { field = value }\nval s = Sparkle", true);
        assert!(!field.tokens.to_string().contains("\"field\""), "{}", field.tokens);
        // (no umbrella: no marker, rustc's error)
        assert!(!translate("val a = Icons.Outlined.Search", false).tokens.to_string().contains("__kompoz_feature"));
    }
}
