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
        let absent = crate::index::absent_library(&name).filter(|l| !icon(l.library));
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
    markers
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
        if !member && !label && !infix {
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
             item\tSparkle\tSparkle\tFunction\t\t\t\tNone\t()\tKOMPOZABLE|REACHABLE\npackage\tSparkle\n",
            false,
        )
        .unwrap();
        ix.add(
            "kompoz-umbrella-index 1\ncrate\tkompoz\n\
             library\tkompoz_ui\tcore\t-\t0\nlibrary\tkompoz_media_player\tmedia\tmedia\t0\n\
             library\tkompoz_extras\textras\textras\t1\n\
             catalog\tModifier\tkompoz_ui\ncatalog\tVideoPlayerSurface\tkompoz_media_player\ncatalog\tSparkle\tkompoz_extras\n",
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
        assert_eq!(ix.items.len(), 2);
        assert_eq!(ix.items[0].kotlin, "Modifier");
        assert_eq!(ix.items[1].flags, crate::index::flags::KOMPOZABLE | crate::index::flags::REACHABLE);
        assert_eq!(
            ix.libraries[1],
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

    #[test]
    fn an_import_of_a_library_the_crate_hasnt() {
        let t = translate("import plyg.kompozr.media.player.VideoPlayerSurface\nfun a() {}", false);
        assert_eq!(
            messages(&t),
            [
                "1:1: `import plyg.kompozr.media.player.VideoPlayerSurface`: `plyg.kompozr.media.player` needs the `media` \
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
}
