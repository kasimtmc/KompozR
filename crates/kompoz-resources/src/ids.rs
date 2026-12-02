//! (stage 15 closing) Android's resource ids: `R.drawable.cat_1` is an `Int` (`@DrawableRes`), what Compose for
//! Android's `painterResource(id)`, `stringResource(id)`, `pluralStringResource(id, count)` and
//! `stringArrayResource(id)` take. A generated `Res` (`kompoz_resources!`) gives each of its resources one
//! (`Res::id::drawable::cat_1()`, what the Kotlin syntax makes of `R.drawable.cat_1`; `Res.drawable.cat_1` stays Compose
//! Multiplatform's resource object): `0xPPTTEEEE` as aapt lays Android's out — its package's byte (Android's apps
//! have 0x7f; a `Res` has one of its package's name, so two in one program differ), its type's (1 drawable, 2 string,
//! 3 string array, 4 plurals, 5 font) and the resource's place among its type's names in order. An id is the same in
//! every run of the program (what a saved navigation key holding one reads back).
//!
//! An id is found by the `Res` that made it: every `Res` registers its ids (with its files) as the program starts
//! (stage 16: a static constructor of the platform's — ELF, Mach-O, PE —; on the web, which has none, every `Res`
//! of the program, found by its export, the first time an id is looked up); one no `Res` known has is Android's
//! `Resources.NotFoundException`.

use std::rc::Rc;
use std::sync::RwLock;

use kompoz_runtime::kompozable;
use kompoz_runtime::kt::KtToString;
use kompoz_ui::draw::Painter;

use crate::resource::{DrawableResource, FontResource, PluralStringResource, StringArrayResource, StringResource};

/// The resource an id names, of its type.
#[derive(Clone, Debug)]
pub enum ResourceOfId {
    DrawableResource(DrawableResource),
    StringResource(StringResource),
    StringArrayResource(StringArrayResource),
    PluralStringResource(PluralStringResource),
    FontResource(FontResource),
}

/// What gives a generated `Res`'s resource of an id.
type IdTable = fn(i32) -> Option<ResourceOfId>;

static TABLES: RwLock<Vec<IdTable>> = RwLock::new(Vec::new());

/// A generated `Res`'s ids made known (it calls this as it registers its files).
#[doc(hidden)]
pub fn register_resource_ids(table: IdTable) {
    let mut tables = TABLES.write().unwrap_or_else(|e| e.into_inner());
    if !tables.contains(&table) {
        tables.push(table);
    }
}

/// The resource of `id`, if a `Res` known has it.
pub fn resource_of_id(id: i32) -> Option<ResourceOfId> {
    #[cfg(all(target_family = "wasm", target_os = "unknown"))]
    register_the_webs();
    let tables = TABLES.read().unwrap_or_else(|e| e.into_inner()).clone();
    tables.iter().find_map(|t| t(id))
}

/// The web's `Res`s registered (once): each exports its registration by a name of the `kompoz_res$` prefix (a wasm
/// global holding the address of a static that holds the function), listed through the page's glue
/// ([`kompoz_web::exported_addresses`], as kompoz-preview's registry gathers previews), since wasm has neither the
/// static constructors the other platforms register them with nor sections a module can read.
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
fn register_the_webs() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        for address in kompoz_web::exported_addresses("kompoz_res$") {
            if address == 0 {
                continue;
            }
            // SAFETY: each export of that prefix is a generated `Res`'s `extern "C" fn()` static (its global holds
            // the static's address in the memory), alive for the whole program.
            let register = unsafe { *(address as usize as *const extern "C" fn()) };
            register();
        }
    });
}

/// Android's `Resources.NotFoundException` of an id.
#[track_caller]
fn not_found(id: i32, kind: &str) -> ! {
    kompoz_runtime::kt::panic_kt("Resources.NotFoundException", &format!("{kind} resource ID #0x{id:x}"))
}

/// The drawable of `id` (panics, Android's `Resources.NotFoundException`, if no `Res` known has one of it).
#[track_caller]
pub fn drawable_resource_by_id(id: i32) -> DrawableResource {
    match resource_of_id(id) {
        Some(ResourceOfId::DrawableResource(r)) => r,
        _ => not_found(id, "Drawable"),
    }
}

/// The string of `id` (panics if there is none).
#[track_caller]
pub fn string_resource_by_id(id: i32) -> StringResource {
    match resource_of_id(id) {
        Some(ResourceOfId::StringResource(r)) => r,
        _ => not_found(id, "String"),
    }
}

/// The plurals of `id` (panics if there are none).
#[track_caller]
pub fn plural_string_resource_by_id(id: i32) -> PluralStringResource {
    match resource_of_id(id) {
        Some(ResourceOfId::PluralStringResource(r)) => r,
        _ => not_found(id, "Plurals"),
    }
}

/// The string array of `id` (panics if there is none).
#[track_caller]
pub fn string_array_resource_by_id(id: i32) -> StringArrayResource {
    match resource_of_id(id) {
        Some(ResourceOfId::StringArrayResource(r)) => r,
        _ => not_found(id, "String array"),
    }
}

/// The font of `id` (panics if there is none).
#[track_caller]
pub fn font_resource_by_id(id: i32) -> FontResource {
    match resource_of_id(id) {
        Some(ResourceOfId::FontResource(r)) => r,
        _ => not_found(id, "Font"),
    }
}

/// What the drawable of `id` paints with (Compose for Android's `painterResource(id)`): its resource's
/// [`painter_resource`](crate::painter_resource).
///
/// Kotlin: `painterResource(id: Int): Painter`
#[kompozable]
pub fn painter_resource_of_id(id: i32) -> Rc<dyn Painter> {
    crate::painter_resource(drawable_resource_by_id(id))
}

/// The string of `id` (Compose for Android's `stringResource(id)`).
///
/// Kotlin: `stringResource(id: Int): String`
#[kompozable]
pub fn string_resource_of_id(id: i32) -> String {
    crate::string_resource(string_resource_by_id(id))
}

/// The string of `id`, formatted (Compose for Android's `stringResource(id, vararg formatArgs)`).
///
/// Kotlin: `stringResource(id: Int, vararg formatArgs: Any): String`
#[kompozable]
pub fn string_resource_of_id_formatted<'a>(id: i32, format_args: &'a [&'a dyn KtToString]) -> String {
    crate::string_resource_formatted(string_resource_by_id(id), format_args)
}

/// The string of `id` for `count` (Compose for Android's `pluralStringResource(id, count)`).
///
/// Kotlin: `pluralStringResource(id: Int, count: Int): String`
#[kompozable]
pub fn plural_string_resource_of_id(id: i32, count: i32) -> String {
    crate::plural_string_resource(plural_string_resource_by_id(id), count)
}

/// The same, formatted (Compose for Android's `pluralStringResource(id, count, vararg formatArgs)`).
///
/// Kotlin: `pluralStringResource(id: Int, count: Int, vararg formatArgs: Any): String`
#[kompozable]
pub fn plural_string_resource_of_id_formatted<'a>(
    id: i32,
    count: i32,
    format_args: &'a [&'a dyn KtToString],
) -> String {
    crate::plural_string_resource_formatted(plural_string_resource_by_id(id), count, format_args)
}

/// The strings of `id` (Compose for Android's `stringArrayResource(id)`).
///
/// Kotlin: `stringArrayResource(id: Int): List<String>`
#[kompozable]
pub fn string_array_resource_of_id(id: i32) -> Vec<String> {
    crate::string_array_resource(string_array_resource_by_id(id))
}
