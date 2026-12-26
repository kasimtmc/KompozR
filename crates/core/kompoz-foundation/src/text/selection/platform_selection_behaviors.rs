//! Smart selection (Compose's PlatformSelectionBehaviors): a long press's or a double click's selection grown to the
//! entity it is in — a URL, an email address, a phone number —, and the hooks before a context menu or a toolbar
//! shows. Compose's Android asks the system's TextClassifier, Compose for desktop has none; KompozR finds those
//! three kinds of entity itself, on every platform (no system classifier is asked: Android's addresses, dates and
//! flight numbers aren't found).

use crate::flags::KompozFoundationFlags;
use kompoz_graphics::Offset;
use kompoz_runtime::{kompozable_block, remember};
use kompoz_text::{LocaleList, TextRange};
use std::rc::Rc;

/// A platform's selection behaviours (Compose's internal PlatformSelectionBehaviors).
pub(crate) trait PlatformSelectionBehaviors {
    /// The range to select after a long press or a double click selected `selection` of `text` (Compose's
    /// `suggestSelectionForLongPressOrDoubleClick`): none, to keep it.
    fn suggest_selection_for_long_press_or_double_click(&self, text: &str, selection: TextRange) -> Option<TextRange>;

    /// Runs before a selectable text's context menu shows (Compose's `onShowContextMenu`): `secondary_click_location`
    /// is the right click's that opened it, if one did.
    fn on_show_context_menu(&self, text: &str, selection: TextRange, secondary_click_location: Option<Offset>);

    /// Runs before a selectable text's toolbar shows (Compose's `onShowSelectionToolbar`).
    fn on_show_selection_toolbar(&self, text: &str, selection: TextRange);
}

/// What kind of text is selected (Compose's internal SelectedTextType): a field's or a static text's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SelectedTextType {
    EditableText,
    StaticText,
}

/// The selection behaviours of a text of `selected_text_type` in `locale_list` (Compose's
/// `rememberPlatformSelectionBehaviors`): KompozR's entity selection, while smart selection is on.
#[track_caller]
pub(crate) fn remember_platform_selection_behaviors(
    selected_text_type: SelectedTextType,
    locale_list: Option<LocaleList>,
) -> Option<Rc<dyn PlatformSelectionBehaviors>> {
    kompozable_block!({
        let _ = (selected_text_type, locale_list);
        let behaviors = remember(|| Rc::new(EntitySelectionBehaviors) as Rc<dyn PlatformSelectionBehaviors>);
        KompozFoundationFlags::is_smart_selection_enabled().then_some(behaviors)
    })
}

/// KompozR's selection behaviours: a selection inside a URL, an email address or a phone number grows to all of
/// it (Android's TextClassifier's `suggestSelection` for those entities).
pub(crate) struct EntitySelectionBehaviors;

impl PlatformSelectionBehaviors for EntitySelectionBehaviors {
    fn suggest_selection_for_long_press_or_double_click(&self, text: &str, selection: TextRange) -> Option<TextRange> {
        let entity = find_entity(text, selection.min(), selection.max())?;
        (entity != TextRange::new(selection.min(), selection.max())).then_some(entity)
    }

    fn on_show_context_menu(&self, _text: &str, _selection: TextRange, _secondary_click_location: Option<Offset>) {}

    fn on_show_selection_toolbar(&self, _text: &str, _selection: TextRange) {}
}

/// How far around a selection an entity is looked for, in bytes.
const SEARCH_RADIUS: usize = 512;

/// The URL, email address or phone number holding `start..end` of `text` (byte offsets), if any.
pub(crate) fn find_entity(text: &str, start: usize, end: usize) -> Option<TextRange> {
    if start >= end || end > text.len() || !text.is_char_boundary(start) || !text.is_char_boundary(end) {
        return None;
    }
    find_phone_number(text, start, end).or_else(|| find_address(text, start, end))
}

/// The run of characters without white space holding `start..end`, its punctuation around cut off.
fn token_around(text: &str, start: usize, end: usize) -> Option<(usize, usize)> {
    if text[start..end].chars().any(char::is_whitespace) {
        return None;
    }
    let lower_limit = floor_boundary(text, start.saturating_sub(SEARCH_RADIUS));
    let upper_limit = ceil_boundary(text, (end + SEARCH_RADIUS).min(text.len()));
    let mut from = start;
    for (i, c) in text[lower_limit..start].char_indices().rev() {
        if c.is_whitespace() {
            break;
        }
        from = lower_limit + i;
    }
    let mut to = end;
    for (i, c) in text[end..upper_limit].char_indices() {
        if c.is_whitespace() {
            break;
        }
        to = end + i + c.len_utf8();
    }
    // Opening punctuation before, closing punctuation and sentence marks after.
    while from < start {
        let c = text[from..].chars().next()?;
        if !matches!(c, '(' | '[' | '{' | '<' | '"' | '\'' | '«' | '“' | '‘') {
            break;
        }
        from += c.len_utf8();
    }
    while to > end {
        let c = text[..to].chars().next_back()?;
        if !matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}' | '>' | '"' | '\'' | '»' | '”' | '’') {
            break;
        }
        to -= c.len_utf8();
    }
    (from <= start && to >= end).then_some((from, to))
}

/// A URL (with a scheme, from `www.`, or a domain name with a path or not) or an email address holding the
/// selection.
fn find_address(text: &str, start: usize, end: usize) -> Option<TextRange> {
    let (from, to) = token_around(text, start, end)?;
    let token = &text[from..to];
    (is_url(token) || is_email(token)).then(|| TextRange::new(from, to))
}

fn is_url(token: &str) -> bool {
    if let Some(i) = token.find("://") {
        let scheme = &token[..i];
        let rest = &token[i + 3..];
        return !scheme.is_empty()
            && scheme.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
            && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
            && !rest.is_empty();
    }
    let host_end = token.find(['/', '?', '#']).unwrap_or(token.len());
    let host = &token[..host_end];
    let host = match host.rsplit_once(':') {
        Some((h, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => h,
        _ => host,
    };
    is_domain(host)
}

fn is_email(token: &str) -> bool {
    let Some((local, domain)) = token.split_once('@') else { return false };
    !local.is_empty()
        && !local.starts_with('.')
        && !local.ends_with('.')
        && local.chars().all(|c| c.is_alphanumeric() || "!#$%&'*+-/=?^_`{|}~.".contains(c))
        && is_domain(domain)
}

/// A domain name of two labels at least, its last (the top level) of lower case letters only (a sentence's end
/// without its space isn't one).
fn is_domain(host: &str) -> bool {
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    let tld = labels[labels.len() - 1];
    tld.chars().count() >= 2
        && tld.chars().all(|c| c.is_alphabetic() && c.is_lowercase())
        && labels.iter().all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|c| c.is_alphanumeric() || c == '-')
        })
}

/// A phone number holding the selection: digits in groups split by one space, hyphen, dot or parentheses, a `+`
/// first maybe, 7 to 15 digits.
fn find_phone_number(text: &str, start: usize, end: usize) -> Option<TextRange> {
    let selected = &text[start..end];
    if !selected.chars().any(|c| c.is_ascii_digit()) || !selected.chars().all(is_phone_char) {
        return None;
    }
    let lower_limit = floor_boundary(text, start.saturating_sub(64));
    let upper_limit = ceil_boundary(text, (end + 64).min(text.len()));
    let mut from = start;
    for (i, c) in text[lower_limit..start].char_indices().rev() {
        if !is_phone_char(c) {
            break;
        }
        from = lower_limit + i;
    }
    let mut to = end;
    for (i, c) in text[end..upper_limit].char_indices() {
        if !is_phone_char(c) {
            break;
        }
        to = end + i + c.len_utf8();
    }
    // Separators at the edges aren't the number's ("(" before it and "+" are).
    while from < start && text[from..].starts_with([' ', '-', '.', ')']) {
        from += 1;
    }
    while to > end && text[..to].ends_with([' ', '-', '.', '(', '+']) {
        to -= 1;
    }
    let candidate = &text[from..to];
    // A number is digits apart from its separators, a "+" first only, no two separators running (but ") ").
    let digits = candidate.chars().filter(char::is_ascii_digit).count();
    if !(7..=15).contains(&digits) || candidate[1..].contains('+') {
        return None;
    }
    let mut previous_separator = false;
    for (i, c) in candidate.char_indices() {
        let separator = !c.is_ascii_digit() && c != '+';
        if separator && previous_separator && !(c == ' ' && candidate[..i].ends_with(')')) {
            return None;
        }
        previous_separator = separator;
    }
    if candidate.matches('(').count() != candidate.matches(')').count() {
        return None;
    }
    // Not part of a longer token (a version, an address of letters and digits).
    let before = text[..from].chars().next_back();
    let after = text[to..].chars().next();
    if before.is_some_and(|c| c.is_alphanumeric()) || after.is_some_and(|c| c.is_alphanumeric()) {
        return None;
    }
    Some(TextRange::new(from, to))
}

fn is_phone_char(c: char) -> bool {
    c.is_ascii_digit() || matches!(c, ' ' | '-' | '.' | '(' | ')' | '+')
}

fn floor_boundary(text: &str, mut i: usize) -> usize {
    while !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn ceil_boundary(text: &str, mut i: usize) -> usize {
    while !text.is_char_boundary(i) {
        i += 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The entity around the first `word` of `text`, as text.
    fn entity<'a>(text: &'a str, word: &str) -> Option<&'a str> {
        let start = text.find(word).unwrap();
        find_entity(text, start, start + word.len()).map(|r| &text[r.min()..r.max()])
    }

    #[test]
    fn urls_are_found() {
        assert_eq!(entity("See https://kompozr.dev/docs?x=1, then.", "kompozr"), Some("https://kompozr.dev/docs?x=1"));
        assert_eq!(entity("Go to www.example.com.", "example"), Some("www.example.com"));
        assert_eq!(entity("(example.org/a/b)", "org"), Some("example.org/a/b"));
        assert_eq!(entity("localhost:8080 is no domain", "localhost"), None);
        assert_eq!(entity("version 1.2.3 here", "2"), None);
        assert_eq!(entity("a sentence.Another one", "sentence"), None);
    }

    #[test]
    fn email_addresses_are_found() {
        assert_eq!(entity("Write to ada.lovelace@example.co.uk!", "lovelace"), Some("ada.lovelace@example.co.uk"));
        assert_eq!(entity("me@localhost", "me"), None);
    }

    #[test]
    fn phone_numbers_are_found() {
        assert_eq!(entity("Call +90 532 123 45 67 now", "532"), Some("+90 532 123 45 67"));
        assert_eq!(entity("Call (555) 123-4567.", "123"), Some("(555) 123-4567"));
        assert_eq!(entity("in 2024 and 2025", "2024"), None);
        assert_eq!(entity("item A123-4567890", "4567890"), None);
    }

    #[test]
    fn behaviours_suggest_only_a_bigger_range() {
        let text = "mail ada@example.com";
        let b = EntitySelectionBehaviors;
        let at = text.find("example").unwrap();
        let suggested = b.suggest_selection_for_long_press_or_double_click(text, TextRange::new(at, at + 7));
        assert_eq!(suggested, Some(TextRange::new(5, text.len())));
        assert_eq!(b.suggest_selection_for_long_press_or_double_click(text, TextRange::new(5, text.len())), None);
        assert_eq!(b.suggest_selection_for_long_press_or_double_click(text, TextRange::new(0, 4)), None);
    }
}
