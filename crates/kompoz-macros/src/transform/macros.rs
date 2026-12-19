//! Macro calls in a `#[kompozable]` body: their tokens transformed as expressions where they parse as such, format
//! strings' `{name}`s naming locals.

use super::*;

impl Transformer {
    /// Macros whose arguments are expressions (`format!`, `vec!`, …): what is in them is a body too.
    pub(super) fn transform_macro(&mut self, mac: &mut Macro) {
        let name = mac.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
        let exprs = [
            "vec",
            "format",
            "println",
            "print",
            "eprintln",
            "eprint",
            "write",
            "writeln",
            "panic",
            "assert",
            "assert_eq",
            "assert_ne",
            "debug_assert",
            "dbg",
            // (the runtime's macros of a value: `mutable_state_of!(TextFieldValue(text, range))`)
            "mutable_state_of",
            "remember_updated_state",
        ];
        // (the kt shims' macros the Kotlin syntax writes — `kt::safe!(a, |it| …)`, `kt::flatten!(…)`,
        // `kt::template!(…)` —: of expressions, whose calls are a composable body's as any)
        let segments: Vec<String> = mac.path.segments.iter().map(|s| s.ident.to_string()).collect();
        let kt = segments.len() >= 2
            && segments[segments.len() - 2] == "kt"
            && matches!(name.as_str(), "safe" | "flatten" | "template");
        if !exprs.contains(&name.as_str()) && !kt && !FORMAT_MACROS.contains(&name.as_str()) {
            return;
        }
        if let Ok(mut items) = Punctuated::<Expr, Token![,]>::parse_terminated.parse2(mac.tokens.clone()) {
            // (a format string's `{count}` of a state variable: its value, as a named argument)
            if !self.plain && FORMAT_MACROS.contains(&name.as_str()) {
                let given: HashSet<String> =
                    items.iter().filter_map(|a| named_arg(a).map(|(n, _)| n.to_string())).collect();
                let format = items.iter().find_map(|a| match a {
                    Expr::Lit(ExprLit { lit: Lit::Str(s), .. }) => Some(s.clone()),
                    _ => None,
                });
                if let Some(f) = format {
                    let mut names = HashSet::new();
                    format_names(&format!("{:?}", f.value()), &mut names);
                    let mut names: Vec<String> =
                        names.into_iter().filter(|n| self.is_state(n) && !given.contains(n)).collect();
                    names.sort();
                    for n in names {
                        let i = name_ident(&n, f.span());
                        items.push(parse_quote_spanned!(f.span()=> #i = #i));
                    }
                }
            }
            for i in items.iter_mut() {
                // (`name = value`: the name is the format's, not a local)
                match named_arg_mut(i) {
                    Some(v) => self.visit_expr_mut(v),
                    None => self.visit_expr_mut(i),
                }
            }
            mac.tokens = quote!(#items);
        }
    }
}

/// Macros of a format string (its `{name}`s name locals).
const FORMAT_MACROS: &[&str] = &[
    "format",
    "print",
    "println",
    "eprint",
    "eprintln",
    "write",
    "writeln",
    "panic",
    "format_args",
    "todo",
    "unimplemented",
    "unreachable",
    "assert",
    "assert_eq",
    "assert_ne",
    "debug_assert",
    "debug_assert_eq",
    "debug_assert_ne",
];
