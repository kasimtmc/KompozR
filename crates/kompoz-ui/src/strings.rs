//! The library's own texts (C++'s `Strings`, Compose's string resources): what its components show (a text field's
//! menu, the title bar's buttons) or tell accessibility services ("Selected"), in the system's language where
//! KompozR has it (English and Turkish; the platform tells the host, `KOMPOZ_LANGUAGE=tr` or `en` decides instead)
//! and in English otherwise; and which languages are written right to left. An app with texts of its own provides
//! them, whole or changed:
//!
//! ```text
//! let mine = Strings { copy: "Duplicate".into(), ..Strings::english() };
//! KompozitionLocalProvider(&[LocalStrings.provides(mine)], content);
//! ```
//!
//! (The pickers' texts come with the Material components that show them.)

use kompoz_runtime::KompozitionLocal;

/// The library's texts in one language.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Strings {
    /// The language they are in (ISO 639).
    pub language: String,
    /// The UI's language as the platform named it, in BCP 47's form (`pt-BR`, `de`): what libraries with
    /// translations of their own pick theirs by (Material's texts, in some 80 languages); KompozR's own are in
    /// [`language`](Strings::language).
    pub locale: String,
    // A text field's or a selection's menu and toolbar.
    pub cut: String,
    pub copy: String,
    pub paste: String,
    pub select_all: String,
    // For accessibility: what icons stand for and states mean.
    pub selected: String,
    pub checked: String,
    pub partially_checked: String,
    pub more_options: String,
    pub submenu: String,
    /// An exposed dropdown menu's arrow; a window's close button.
    pub open: String,
    pub close: String,
    /// A split button's trailing arrow.
    pub open_menu: String,
    pub close_menu: String,
    /// A snackbar's close button.
    pub dismiss: String,
    /// A bottom sheet's.
    pub drag_handle: String,
    pub pull_to_refresh: String,
    pub refreshing: String,
    /// The title bar KompozR draws where the desktop leaves a window undecorated (its close button: `close`).
    pub minimize: String,
    pub maximize: String,
    pub restore: String,
    /// A time picker's.
    pub am: String,
    pub pm: String,
    pub hour: String,
    pub minute: String,
    /// A tooltip anchor's long-click action, and a tooltip's pane title (Compose's BasicTooltipStrings).
    pub tooltip_label: String,
    pub tooltip_description: String,
    /// (stage 16 C1) An expandable part's state and the actions that open and close it (a Disclosure's button).
    pub expanded: String,
    pub collapsed: String,
    pub expand: String,
    pub collapse: String,
    /// A number field's buttons (NumberField).
    pub increase: String,
    pub decrease: String,
    /// A chip's close button (ChipTextField), before the chip's text.
    pub remove: String,
    /// A toast's type, said for its icon (Toaster).
    pub success: String,
    pub information: String,
    pub warning: String,
    pub error: String,
    /// The language's decimal separator: a number field's text, typed and shown.
    pub decimal_separator: String,
    /// What a WebView shows where its platform has no engine to show pages with (C++'s `webViewUnavailable`).
    pub web_view_unavailable: String,
    /// (stage 16 C2) A stepper's step (KotStep), said for its indicator, and its state.
    pub step: String,
    pub step_not_completed: String,
    pub step_current: String,
    pub step_completed: String,
    /// A data table's sorted column, said of its header (DataTable).
    pub sorted_ascending: String,
    pub sorted_descending: String,
    /// A file dialog's title where the platform's has none of its own (Linux's portal, zenity, kdialog): FileKit's
    /// launchers (C++'s `openFile`, `openFiles`, `saveFile`, `selectFolder`).
    pub open_file: String,
    pub open_files: String,
    pub save_file: String,
    pub select_folder: String,
}

impl Strings {
    /// English's.
    pub fn english() -> Strings {
        let s = |t: &str| t.to_string();
        Strings {
            language: s("en"),
            locale: s("en"),
            cut: s("Cut"),
            copy: s("Copy"),
            paste: s("Paste"),
            select_all: s("Select all"),
            selected: s("Selected"),
            checked: s("Checked"),
            partially_checked: s("Partially checked"),
            more_options: s("More options"),
            submenu: s("Submenu"),
            open: s("Open"),
            close: s("Close"),
            open_menu: s("Open menu"),
            close_menu: s("Close menu"),
            dismiss: s("Dismiss"),
            drag_handle: s("Drag handle"),
            pull_to_refresh: s("Pull to refresh"),
            refreshing: s("Refreshing"),
            minimize: s("Minimize"),
            maximize: s("Maximize"),
            restore: s("Restore"),
            am: s("AM"),
            pm: s("PM"),
            hour: s("Hour"),
            minute: s("Minute"),
            tooltip_label: s("show tooltip"),
            tooltip_description: s("tooltip"),
            expanded: s("Expanded"),
            collapsed: s("Collapsed"),
            expand: s("Expand"),
            collapse: s("Collapse"),
            increase: s("Increase"),
            decrease: s("Decrease"),
            remove: s("Remove"),
            success: s("Success"),
            information: s("Information"),
            warning: s("Warning"),
            error: s("Error"),
            decimal_separator: s("."),
            web_view_unavailable: s("Web pages can't be shown here"),
            step: s("Step"),
            step_not_completed: s("Not completed"),
            step_current: s("Current step"),
            step_completed: s("Completed"),
            sorted_ascending: s("Sorted ascending"),
            sorted_descending: s("Sorted descending"),
            open_file: s("Open File"),
            open_files: s("Open Files"),
            save_file: s("Save File"),
            select_folder: s("Select Folder"),
        }
    }

    /// Turkish's.
    pub fn turkish() -> Strings {
        let s = |t: &str| t.to_string();
        Strings {
            language: s("tr"),
            locale: s("tr"),
            cut: s("Kes"),
            copy: s("Kopyala"),
            paste: s("Yapıştır"),
            select_all: s("Tümünü seç"),
            selected: s("Seçili"),
            checked: s("İşaretli"),
            partially_checked: s("Kısmen işaretli"),
            more_options: s("Diğer seçenekler"),
            submenu: s("Alt menü"),
            open: s("Aç"),
            close: s("Kapat"),
            open_menu: s("Menüyü aç"),
            close_menu: s("Menüyü kapat"),
            dismiss: s("Kapat"),
            drag_handle: s("Sürükleme tutamacı"),
            pull_to_refresh: s("Yenilemek için çekin"),
            refreshing: s("Yenileniyor"),
            minimize: s("Simge durumuna küçült"),
            maximize: s("Ekranı kapla"),
            restore: s("Önceki boyutuna getir"),
            am: s("ÖÖ"),
            pm: s("ÖS"),
            hour: s("Saat"),
            minute: s("Dakika"),
            tooltip_label: s("ipucunu göster"),
            tooltip_description: s("ipucu"),
            expanded: s("Açık"),
            collapsed: s("Kapalı"),
            expand: s("Aç"),
            collapse: s("Kapat"),
            increase: s("Artır"),
            decrease: s("Azalt"),
            remove: s("Kaldır"),
            success: s("Başarılı"),
            information: s("Bilgi"),
            warning: s("Uyarı"),
            error: s("Hata"),
            decimal_separator: s(","),
            web_view_unavailable: s("Web sayfaları burada gösterilemiyor"),
            step: s("Adım"),
            step_not_completed: s("Tamamlanmadı"),
            step_current: s("Şimdiki adım"),
            step_completed: s("Tamamlandı"),
            sorted_ascending: s("Artan sırada"),
            sorted_descending: s("Azalan sırada"),
            open_file: s("Dosya Aç"),
            open_files: s("Dosyaları Aç"),
            save_file: s("Dosyayı Kaydet"),
            select_folder: s("Klasör Seç"),
        }
    }

    /// A language as the platform names it ("tr", "tr-TR", "tr_TR.UTF-8"): Turkish's, else English's, with that
    /// language as their [`locale`](Strings::locale).
    pub fn for_language(language: &str) -> Strings {
        let b = language.as_bytes();
        let turkish = b.len() >= 2
            && b[0].eq_ignore_ascii_case(&b't')
            && b[1].eq_ignore_ascii_case(&b'r')
            && (b.len() == 2 || !b[2].is_ascii_alphabetic());
        let strings = if turkish { Strings::turkish() } else { Strings::english() };
        Strings { locale: language_tag(language), ..strings }
    }
}

/// A platform's language name ("pt_BR.UTF-8", "de-DE", "sr_RS@latin", "zh-Hant-TW") in BCP 47's form: its language
/// in lower case, its script and region as BCP 47 writes them ("pt-BR", "zh-Hant-TW"); English's for none (an empty
/// one, POSIX's "C").
pub fn language_tag(name: &str) -> String {
    let name = name.split(['.', '@']).next().unwrap_or("");
    let mut parts = name.split(['-', '_']).filter(|p| !p.is_empty());
    let language = match parts.next() {
        Some(l) if l.chars().all(|c| c.is_ascii_alphabetic()) && l != "C" && !l.eq_ignore_ascii_case("posix") => {
            l.to_ascii_lowercase()
        }
        _ => return "en".to_string(),
    };
    let mut tag = language;
    for part in parts {
        let alpha = part.chars().all(|c| c.is_ascii_alphabetic());
        if alpha && part.len() == 4 {
            // (a script: title case)
            tag.push('-');
            tag.push_str(&part[..1].to_ascii_uppercase());
            tag.push_str(&part[1..].to_ascii_lowercase());
        } else if (alpha && part.len() == 2) || (part.len() == 3 && part.chars().all(|c| c.is_ascii_digit())) {
            tag.push('-');
            tag.push_str(&part.to_ascii_uppercase());
        } else {
            break;
        }
    }
    tag
}

impl Strings {
    /// Its [`locale`](Strings::locale)'s language (`pt` of `pt-BR`).
    pub fn locale_language(&self) -> &str {
        self.locale.split('-').next().unwrap_or("")
    }

    /// Its [`locale`](Strings::locale)'s region (`BR` of `pt-BR`), or empty.
    pub fn locale_region(&self) -> &str {
        self.locale.split('-').skip(1).find(|p| p.len() != 4).unwrap_or("")
    }
}

impl Default for Strings {
    /// English's.
    fn default() -> Self {
        Strings::english()
    }
}

/// Whether a language ("ar", "fa-IR", "he_IL.UTF-8") is written right to left (C++'s `isRtlLanguage`): Arabic,
/// Central Kurdish, Dhivehi, Persian, Hebrew (and its old code), Kashmiri, Pashto, Sindhi, Uyghur, Urdu, Yiddish.
pub fn is_rtl_language(tag: &str) -> bool {
    let language: String = tag.chars().take_while(|&c| c != '-' && c != '_').map(|c| c.to_ascii_lowercase()).collect();
    const RTL: [&str; 12] = ["ar", "ckb", "dv", "fa", "he", "iw", "ks", "ps", "sd", "ug", "ur", "yi"];
    RTL.contains(&language.as_str())
}

/// The library's texts (C++'s LocalStrings): the host's, in the system's language.
pub static LocalStrings: KompozitionLocal<Strings> = KompozitionLocal::new(Strings::english);
