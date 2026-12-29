//! (stage 20) Kotlin calls that are the app crate's own macros: what only the app's build knows (its manifest's
//! values, read by a macro expanded in the app's crate), which no function of a library can give.
//!
//! [`APP_MACROS`] is the one table: a Kotlin function called with nothing (`appUpdates()`) becomes the umbrella's
//! macro (`::kompoz::app_updates!()`; `::kompoz_macros::app_updates!()` for an app on the crates directly), its value
//! converted to the Kotlin type the row says. A name the file declares itself (a local, its own function or value,
//! a class, a member of the receiver in scope) keeps the file's meaning. A later macro of the same kind adds a row, and a row of the golden test
//! `tests/golden/app_macros.kr`.

use super::Gen;
use super::resolve::{IntTy, Ty};
use crate::ast::{Arg, Expr, ExprKind, Lambda, TypeArg};
use proc_macro2::{Span, TokenStream};
use quote::quote_spanned;

/// How a row's macro value becomes its Kotlin type's Rust value.
#[derive(Clone, Copy, Debug)]
pub(crate) enum AppMacroValue {
    /// A `&'static str` made a Kotlin `String`.
    String,
    /// A `&'static [u8]` made a Kotlin `ByteArray` (`Vec<u8>`).
    Bytes,
    /// The value as the macro gives it, of the Rust type named (an API type).
    Named(&'static str),
}

/// One Kotlin call lowered to an app-crate macro.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AppMacro {
    /// The Kotlin function's name, called with nothing.
    pub kotlin: &'static str,
    /// The macro's name in the umbrella (`kompoz::…!`) and in kompoz-macros.
    pub rust: &'static str,
    pub value: AppMacroValue,
}

/// The Kotlin calls that are the app crate's macros.
pub(crate) const APP_MACROS: &[AppMacro] = &[
    // the manifest's [package.metadata.kompoz.updates], the updater's AppUpdateConfig
    AppMacro { kotlin: "appUpdates", rust: "app_updates", value: AppMacroValue::Named("AppUpdateConfig") },
    // the app's reverse-DNS id ([package.metadata.kompoz] id)
    AppMacro { kotlin: "appId", rust: "app_id", value: AppMacroValue::String },
    // the app's icon, a PNG of its manifest's icons
    AppMacro { kotlin: "appIcon", rust: "app_icon", value: AppMacroValue::Bytes },
];

impl AppMacroValue {
    fn ty(self) -> Ty {
        match self {
            AppMacroValue::String => Ty::String,
            AppMacroValue::Bytes => Ty::List(Box::new(Ty::OtherInt(IntTy::U8))),
            AppMacroValue::Named(name) => Ty::named(name),
        }
    }
}

impl Gen<'_, '_> {
    /// The row of [`APP_MACROS`] a call is, if it is one: its name alone, nothing given, and not a name of the
    /// file's own.
    pub(crate) fn app_macro(
        &self,
        callee: &Expr,
        type_args: &[TypeArg],
        args: &[Arg],
        trailing: Option<&Lambda>,
    ) -> Option<&'static AppMacro> {
        let ExprKind::Name(n) = &callee.kind else { return None };
        if !type_args.is_empty() || !args.is_empty() || trailing.is_some() {
            return None;
        }
        let row = APP_MACROS.iter().find(|m| m.kotlin == n.name)?;
        let own = self.is_local(&n.name)
            || self.file.functions.contains_key(&n.name)
            || self.file.vals.contains_key(&n.name)
            || self.user_class(&n.name).is_some()
            || self.implicit_this_for(&n.name, true).is_some()
            || self.receivers.iter().any(|r| {
                super::resolve::members_of(&r.ty, &n.name).next().is_some()
                    || self.receiver_extension(&n.name, r).is_some()
            });
        (!own).then_some(row)
    }

    /// The type of a call that is a row of [`APP_MACROS`].
    pub(crate) fn app_macro_ty(&self, e: &Expr) -> Option<Ty> {
        let ExprKind::Call { callee, type_args, args, trailing_lambda } = &e.kind else { return None };
        Some(self.app_macro(callee, type_args, args, trailing_lambda.as_deref())?.value.ty())
    }

    /// The macro call of a row, at `span`, and its type.
    pub(crate) fn app_macro_call(&self, row: &AppMacro, span: Span) -> (TokenStream, Ty) {
        let name = proc_macro2::Ident::new(row.rust, span);
        let call = match &self.cx.paths.umbrella {
            Some(umbrella) => quote_spanned!(span=> #umbrella::#name!()),
            None => quote_spanned!(span=> ::kompoz_macros::#name!()),
        };
        let ts = match row.value {
            AppMacroValue::String => quote_spanned!(span=> ::std::string::String::from(#call)),
            AppMacroValue::Bytes => quote_spanned!(span=> <[u8]>::to_vec(#call)),
            AppMacroValue::Named(_) => call,
        };
        (ts, row.value.ty())
    }
}

#[cfg(test)]
mod tests {
    use super::APP_MACROS;
    use crate::{OneSpan, Options, Paths, Pos, translate};

    /// Each row's call as the generated Rust has it, through the umbrella and through the crates themselves.
    #[test]
    fn each_row_is_its_macro_through_either_path() {
        let umbrella = Paths::umbrella(&proc_macro2::Ident::new("kompoz", proc_macro2::Span::call_site()));
        for row in APP_MACROS {
            let text = format!("fun f() {{ val v = {}() }}", row.kotlin);
            for (paths, path) in [(umbrella.clone(), "kompoz"), (Paths::default(), "kompoz_macros")] {
                let opts = Options { paths, ..Default::default() };
                let t = translate(&text, Pos::start(1, 1), &OneSpan::default(), &opts);
                let rust = t.tokens.to_string().replace(' ', "");
                assert!(rust.contains(&format!("::{path}::{}!()", row.rust)), "{}: {rust}", row.kotlin);
                assert!(t.diagnostics.is_empty(), "{}: {:?}", row.kotlin, t.diagnostics);
            }
        }
    }
}
