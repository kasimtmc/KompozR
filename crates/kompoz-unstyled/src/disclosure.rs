//! Compose Unstyled's Disclosure (the C++ Kompoz's disclosure.hpp): its button and content find the disclosure
//! they are in through a composition local.

use kompoz_animation::{
    AnimatedVisibility, AnimatedVisibilityScope, EnterTransition, ExitTransition, expand_vertically, fade_in, fade_out,
    shrink_vertically,
};
use kompoz_foundation::prelude::*;
use kompoz_runtime::{KompozitionLocal, KompozitionLocalProvider, kompozable};
use kompoz_ui::semantics::{CustomAccessibilityAction, Role, SemanticsConfiguration};
use kompoz_ui::strings::LocalStrings;
use kompoz_ui::{Alignment, Modifier};
use std::rc::Rc;

/// The disclosure a button and content are in: open or not, and what to tell to change that.
struct DisclosureData {
    expanded: bool,
    on_expanded_change: Rc<dyn Fn(bool)>,
}

// (the same when open alike and telling the same closure: what reads it is composed again otherwise)
impl PartialEq for DisclosureData {
    fn eq(&self, other: &Self) -> bool {
        self.expanded == other.expanded && Rc::ptr_eq(&self.on_expanded_change, &other.on_expanded_change)
    }
}

impl DisclosureData {
    fn toggle(&self) {
        (self.on_expanded_change)(!self.expanded);
    }
}

static LocalDisclosure: KompozitionLocal<Option<Rc<DisclosureData>>> = KompozitionLocal::new(|| None);

#[track_caller]
fn disclosure_for(what: &str) -> Rc<DisclosureData> {
    LocalDisclosure.current().unwrap_or_else(|| panic!("{what} outside a Disclosure's content"))
}

/// A part of the screen that opens and closes (Compose Unstyled's `Disclosure`): open while `expanded`, a change
/// asked for told to `on_expanded_change`; `content` its [`DisclosureButton`] and [`DisclosedContent`] (and whatever
/// else), in a column.
///
/// Kotlin: `Disclosure(expanded: Boolean, onExpandedChange: (Boolean) -> Unit, modifier: Modifier = Modifier, content: () -> Unit)`
#[kompozable]
pub fn Disclosure(
    expanded: bool,
    on_expanded_change: impl Fn(bool) + 'static,
    #[default(Modifier)] modifier: Modifier,
    content: impl Fn() + 'static,
) {
    let data = Rc::new(DisclosureData { expanded, on_expanded_change: Rc::new(on_expanded_change) });
    let content = Rc::new(content);
    Column(modifier, move || {
        let content = content.clone();
        KompozitionLocalProvider(&[LocalDisclosure.provides(Some(data.clone()))], move || content());
    });
}

/// The button that opens and closes the disclosure it is in (Compose Unstyled's `DisclosureButton`): a click, Enter
/// or Space; `content` in a box aligned by `content_alignment`, inside `content_padding`; `indication` the press's
/// (`None`: none; by default [`LocalIndication`]'s). To accessibility services: a button, expanded or collapsed, with
/// a custom action that collapses or expands it ([`Strings`](kompoz_ui::strings::Strings)' words).
///
/// Kotlin: `DisclosureButton(modifier: Modifier = Modifier, enabled: Boolean = true, contentPadding: PaddingValues = PaddingValues(), indication: Indication? = LocalIndication.current, interactionSource: MutableInteractionSource? = null, contentAlignment: Alignment = Alignment.CenterStart, content: () -> Unit)`
#[kompozable]
pub fn DisclosureButton(
    #[default(Modifier)] modifier: Modifier,
    #[default(true)] enabled: bool,
    #[default(PaddingValues::Zero)] content_padding: PaddingValues,
    #[default(Some(LocalIndication.current()))] indication: Option<Rc<dyn Indication>>,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
    #[default(Alignment::CenterStart)] content_alignment: Alignment,
    content: impl Fn() + 'static,
) {
    let d = disclosure_for("DisclosureButton");
    let strings = LocalStrings.current();
    let state = if d.expanded { strings.expanded.clone() } else { strings.collapsed.clone() };
    let action = if d.expanded { strings.collapse.clone() } else { strings.expand.clone() };
    let (told, clicked) = (d.clone(), d.clone());
    let semantics = Modifier.semantics_with(false, move |c: &mut SemanticsConfiguration| {
        c.set_state_description(state.clone());
        c.set_role(Role::Button);
        if enabled {
            let told = told.clone();
            c.set_custom_actions(vec![CustomAccessibilityAction::new(action.clone(), move || {
                told.toggle();
                true
            })]);
        }
    });
    Box(
        modifier = modifier
            .then(semantics)
            .clickable_indication_with(interaction_source, indication, enabled, None, None, move || clicked.toggle())
            .padding_values(content_padding),
        content_alignment = content_alignment,
        content = || content(),
    );
}

/// What the disclosure it is in shows while open (Compose Unstyled's `DisclosedContent`): composed while it is open,
/// coming in with `enter` and going with `exit`, gone once it has gone out.
///
/// Kotlin: `DisclosedContent(modifier: Modifier = Modifier, enter: EnterTransition = fadeIn() + expandVertically(), exit: ExitTransition = fadeOut() + shrinkVertically(), content: () -> Unit)`
#[kompozable]
pub fn DisclosedContent(
    #[default(Modifier)] modifier: Modifier,
    #[default(fade_in() + expand_vertically())] enter: EnterTransition,
    #[default(fade_out() + shrink_vertically())] exit: ExitTransition,
    content: impl Fn() + 'static,
) {
    let d = disclosure_for("DisclosedContent");
    AnimatedVisibility(d.expanded, modifier, enter, exit, content = move |_: &AnimatedVisibilityScope| content());
}

/// [`Disclosure`] by Compose Unstyled 2's name.
///
/// Kotlin: `UnstyledDisclosure(expanded: Boolean, onExpandedChange: (Boolean) -> Unit, modifier: Modifier = Modifier, content: () -> Unit)`
#[kompozable]
pub fn UnstyledDisclosure(
    expanded: bool,
    on_expanded_change: impl Fn(bool) + 'static,
    #[default(Modifier)] modifier: Modifier,
    content: impl Fn() + 'static,
) {
    Disclosure(expanded, on_expanded_change, modifier = modifier, content = content);
}

/// [`DisclosureButton`] by Compose Unstyled 2's name.
#[kompozable]
pub fn UnstyledDisclosureButton(
    #[default(Modifier)] modifier: Modifier,
    #[default(true)] enabled: bool,
    #[default(PaddingValues::Zero)] content_padding: PaddingValues,
    #[default(Some(LocalIndication.current()))] indication: Option<Rc<dyn Indication>>,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
    #[default(Alignment::CenterStart)] content_alignment: Alignment,
    content: impl Fn() + 'static,
) {
    DisclosureButton(
        modifier = modifier,
        enabled = enabled,
        content_padding = content_padding,
        indication = indication,
        interaction_source = interaction_source,
        content_alignment = content_alignment,
        content = content,
    );
}

/// [`DisclosedContent`] by Compose Unstyled 2's name.
#[kompozable]
pub fn UnstyledDisclosedContent(
    #[default(Modifier)] modifier: Modifier,
    #[default(fade_in() + expand_vertically())] enter: EnterTransition,
    #[default(fade_out() + shrink_vertically())] exit: ExitTransition,
    content: impl Fn() + 'static,
) {
    DisclosedContent(modifier = modifier, enter = enter, exit = exit, content = content);
}
