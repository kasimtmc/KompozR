//! Links that open the app at a destination (KompozR's own; the idea of Navigation 2's Android-only
//! `NavDeepLinkBuilder`, which makes a `PendingIntent` from a destination and its arguments): a destination's deep
//! link pattern filled with its arguments ([`NavController::deep_link_to`](crate::NavController::deep_link_to)),
//! then given to the app as each platform opens it — on the desktop as the program's argument (`my-app
//! kompoz://item/42`), on the web as its page's address's fragment ([`web_address`]), on Android as an intent's
//! data ([`android_intent_uri`]: what a notification's or a shortcut's `PendingIntent` is made from).

/// `pattern` (a deep link's URI pattern: `kompoz://item/{id}?q={q}#{part}`) with its arguments' texts, `values(name)`
/// (already written as a URI holds them: a [`NavType`](crate::NavType)'s `serialize_as_value`, encoded; several for
/// a collection's repeated query parameter). A path's or a fragment's argument takes one value; a query parameter
/// without all of its values is left out, as an optional argument's is. None where the path or the fragment lacks
/// one, or the pattern has a wildcard (`.*`: no text to write for it).
pub(crate) fn fill_uri_pattern(pattern: &str, values: &dyn Fn(&str) -> Option<Vec<String>>) -> Option<String> {
    let (rest, fragment) = match pattern.split_once('#') {
        Some((r, f)) => (r, Some(f)),
        None => (pattern, None),
    };
    let (path, query) = match rest.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (rest, None),
    };
    if path.contains(".*") {
        return None;
    }
    let one = |name: &str| values(name).and_then(|v| if v.len() == 1 { v.into_iter().next() } else { None });
    let mut out = fill_each(path, &one)?;
    if let Some(query) = query {
        let mut params = Vec::new();
        for param in query.split('&').filter(|p| !p.is_empty()) {
            let Some((key, template)) = param.split_once('=') else {
                params.push(param.to_string());
                continue;
            };
            // (one argument alone: its values each a parameter, a collection's repeated)
            if let Some(name) = template.strip_prefix('{').and_then(|t| t.strip_suffix('}'))
                && !name.contains(['{', '}'])
            {
                for v in values(name).unwrap_or_default() {
                    params.push(format!("{key}={v}"));
                }
                continue;
            }
            if let Some(filled) = fill_each(template, &one) {
                params.push(format!("{key}={filled}"));
            }
        }
        if !params.is_empty() {
            out.push('?');
            out.push_str(&params.join("&"));
        }
    }
    if let Some(fragment) = fragment {
        out.push('#');
        out.push_str(&fill_each(fragment, &one)?);
    }
    Some(out)
}

/// `text`'s `{name}`s each replaced by `one(name)`; None if one has none.
fn fill_each(text: &str, one: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let close = rest[open..].find('}')? + open;
        out.push_str(&one(&rest[open + 1..close])?);
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// The Android intent that opens `link` in the app `application_id` (an `ACTION_VIEW` of it, the app's own: its
/// activity's intent filter for the link's scheme takes it, and `KompozActivity` gives the link to the app's
/// navigation), written as Android's `Intent.toUri(Intent.URI_INTENT_SCHEME)` writes it —
/// `intent://item/42#Intent;scheme=kompoz;action=android.intent.action.VIEW;package=dev.kompozr.showcase;end` —:
/// `Intent.parseUri(uri, Intent.URI_INTENT_SCHEME)` makes it again, for a notification's or a shortcut's
/// `PendingIntent`. A link without a scheme (a route's path) is the intent's data as it is.
///
/// Kotlin: `androidIntentUri(link: String, applicationId: String): String`
pub fn android_intent_uri(link: &str, application_id: &str) -> String {
    let (scheme, rest) = match link.split_once(':') {
        Some((s, r)) if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) => {
            (Some(s), r)
        }
        _ => (None, link),
    };
    // (the data as it is, a fragment of its own too: `parseUri` takes the intent's part from the last `#`)
    let mut uri = format!("intent:{rest}#Intent;");
    if let Some(scheme) = scheme {
        uri.push_str(&format!("scheme={scheme};"));
    }
    uri.push_str("action=android.intent.action.VIEW;");
    uri.push_str(&format!("package={application_id};end"));
    uri
}

/// The web app's address at `page` (`https://example.com/app/`, its own fragment replaced) that opens `link`: the
/// link as the address's fragment, which the web platform gives the app's navigation as it starts (and as it
/// changes).
///
/// Kotlin: `webAddress(page: String, link: String): String`
pub fn web_address(page: &str, link: &str) -> String {
    let page = page.split_once('#').map_or(page, |(p, _)| p);
    format!("{page}#{link}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(name: &str) -> Option<Vec<String>> {
        match name {
            "id" => Some(vec!["42".into()]),
            "q" => Some(vec!["a%20b".into()]),
            "tags" => Some(vec!["x".into(), "y".into()]),
            "none" => Some(vec![]),
            "first" => Some(vec!["Ada".into()]),
            "last" => Some(vec!["Lovelace".into()]),
            _ => None,
        }
    }

    #[test]
    fn a_pattern_is_filled_with_its_arguments() {
        let fill = |p: &str| fill_uri_pattern(p, &values);
        assert_eq!(fill("kompoz://item/{id}").as_deref(), Some("kompoz://item/42"));
        assert_eq!(fill("kompoz://item/{id}?q={q}&t={tags}").as_deref(), Some("kompoz://item/42?q=a%20b&t=x&t=y"));
        // (a query parameter without a value left out; a path's or a fragment's: no link)
        assert_eq!(fill("kompoz://item/{id}?q={missing}&n={none}").as_deref(), Some("kompoz://item/42"));
        assert_eq!(
            fill("kompoz://user?name={first}_{last}#{id}").as_deref(),
            Some("kompoz://user?name=Ada_Lovelace#42")
        );
        assert_eq!(fill("kompoz://item/{missing}"), None);
        assert_eq!(fill("kompoz://doc#{missing}"), None);
        assert_eq!(fill("kompoz://files/.*/end"), None);
        assert_eq!(fill("kompoz://item/{tags}"), None);
    }

    #[test]
    fn a_link_as_each_platform_opens_the_app_with_it() {
        assert_eq!(
            android_intent_uri("kompoz://item/42?q=a%20b", "dev.kompozr.showcase"),
            "intent://item/42?q=a%20b#Intent;scheme=kompoz;action=android.intent.action.VIEW;\
             package=dev.kompozr.showcase;end"
        );
        assert_eq!(
            android_intent_uri("https://example.com/a#part", "com.example.app"),
            "intent://example.com/a#part#Intent;scheme=https;action=android.intent.action.VIEW;\
             package=com.example.app;end"
        );
        assert_eq!(
            web_address("https://example.com/app/#old", "kompoz://item/42"),
            "https://example.com/app/#kompoz://item/42"
        );
        assert_eq!(web_address("http://127.0.0.1:8765/", "item/42"), "http://127.0.0.1:8765/#item/42");
    }
}
