//! FileKit in Kotlin's syntax, as its README writes it: a sample app's Notes
//! (`file_dialogs_as_filekit_writes_them`: launchers, a mode's result, the WithState states — (stage 16 K5) a
//! multi-file mode's `is FileKitPickerState.Completed` too —, the coroutine API, a file's text and bytes), over a
//! file dialog of the test's and real files.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::filekit::file_dialog::{
    FileDialogDone, FileDialogKind, FileDialogRequest, FileDialogResult, FileKitTypeKind,
};
use kompoz::filekit::{FileDialogs, set_file_dialogs};
use kompoz::prelude::*;
use kompoz::test::KompozTestRule;
use kompoz::ui::platform::PlatformCallbacks;
use std::cell::RefCell;
use std::rc::Rc;

kompoz! {
    @Kompozable
    fun Notes(folder: String) {
        var text by remember { mutableStateOf("") }
        var picked by remember { mutableStateOf("yok") }
        val scope = rememberCoroutineScope()
        val open = rememberFilePickerLauncher(type = FileKitType.File("txt", "md")) { file ->
            if (file != null) scope.launch {
                picked = file.name
                text = file.readString()
            }
        }
        val many = rememberFilePickerLauncher(mode = FileKitMode.Multiple(maxItems = 2), type = FileKitType.ImageAndVideo) { files ->
            picked = files?.joinToString { it.nameWithoutExtension } ?: "yok"
        }
        val save = rememberFileSaverLauncher(dialogSettings = FileKitDialogSettings(title = "Kaydet")) { file ->
            if (file != null) scope.launch { file.writeString(text + "!") }
        }
        val states = rememberFilePickerLauncher(mode = FileKitMode.SingleWithState, onError = { picked = it.message ?: "" }) { state ->
            when (state) {
                is FileKitPickerState.Started -> picked = "${state.total} başladı"
                is FileKitPickerState.Completed -> picked = state.result.extension
                else -> {}
            }
        }
        // ((stage 16 K5) a multi-file WithState mode's states: `is`/`as?` of `Completed` typed as Kotlin infers it,
        // its result a list)
        val manyStates = rememberFilePickerLauncher(mode = FileKitMode.MultipleWithState(maxItems = 3)) { state ->
            when (state) {
                is FileKitPickerState.Started -> picked = "${state.total} başladı"
                is FileKitPickerState.Completed -> picked = "${state.result.size}: " + state.result.joinToString { it.name }
                else -> {}
            }
            val done = state as? FileKitPickerState.Completed
            if (done != null) picked += " ${done.result.first().extension}"
            if (state is FileKitPickerState.Completed) picked += " ${state.result.size}"
        }
        Column {
            Text("metin: $text")
            Text("seçilen: $picked")
            Button(onClick = { open.launch() }) { Text("Aç") }
            Button(onClick = { many.launch() }) { Text("Çok") }
            Button(onClick = { save.launch(suggestedName = "notlar", defaultExtension = "txt") }) { Text("Kaydet") }
            Button(onClick = { states.launch() }) { Text("Durum") }
            Button(onClick = { manyStates.launch() }) { Text("Çok durum") }
            Button(onClick = {
                scope.launch {
                    val dir = FileKit.openDirectoryPicker(directory = PlatformFile(folder))
                    if (dir != null) {
                        val file = PlatformFile(dir, "b.bin")
                        file.write("bayt".encodeToByteArray())
                        val bytes: ByteArray = file.readBytes()
                        picked = "${bytes.size} ${bytes.decodeToString()} ${dir.list().size}"
                    }
                }
            }) { Text("Klasör") }
        }
    }
}

/// The platform's file dialog, as the test gives it: what it was asked, and what it answers.
#[derive(Default)]
struct FakeFileDialog {
    asked: RefCell<Vec<FileDialogRequest>>,
    answer: RefCell<FileDialogResult>,
}

impl FileDialogs for FakeFileDialog {
    fn show(&self, _: &dyn PlatformCallbacks, request: &FileDialogRequest, done: FileDialogDone) {
        self.asked.borrow_mut().push(request.clone());
        done(self.answer.borrow().clone());
    }
}

impl FakeFileDialog {
    fn answer(&self, files: &[String]) {
        *self.answer.borrow_mut() = FileDialogResult::chosen(files.to_vec());
    }
    fn last(&self) -> FileDialogRequest {
        self.asked.borrow().last().unwrap().clone()
    }
}

fn file_dialogs_as_filekit_writes_them() {
    let root = std::env::temp_dir().join(format!("kompoz-filekit-kotlin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("a.txt"), "merhaba").unwrap();
    let folder = root.to_string_lossy().into_owned();
    let f = folder.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || Notes(f.clone())));
    let dialog = Rc::new(FakeFileDialog::default());
    set_file_dialogs(Some(dialog.clone()));
    let path = |name: &str| root.join(name).to_string_lossy().into_owned();

    dialog.answer(&[path("a.txt")]);
    rule.on_node_with_text("Aç").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("metin: merhaba").assert_exists();
    rule.on_node_with_text("seçilen: a.txt").assert_exists();
    assert_eq!(dialog.last().r#type.extensions, ["txt", "md"]);

    dialog.answer(&["/p/x.png".into(), "/p/y.mp4".into(), "/p/z.png".into()]);
    rule.on_node_with_text("Çok").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("seçilen: x, y").assert_exists();
    let asked = dialog.last();
    assert!(asked.max_items == Some(2) && asked.r#type.kind == FileKitTypeKind::ImageAndVideo);

    dialog.answer(&[path("notlar.txt")]);
    rule.on_node_with_text("Kaydet").perform_click();
    rule.wait_for_idle();
    let asked = dialog.last();
    assert!(asked.suggested_name == "notlar" && asked.title.as_deref() == Some("Kaydet"));
    assert_eq!(std::fs::read_to_string(root.join("notlar.txt")).unwrap(), "merhaba!");

    dialog.answer(&["/p/q.pdf".into()]);
    rule.on_node_with_text("Durum").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("seçilen: pdf").assert_exists();

    dialog.answer(&["/p/x.png".into(), "/p/y.mp4".into()]);
    rule.on_node_with_text("Çok durum").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("seçilen: 2: x.png, y.mp4 png 2").assert_exists();
    assert_eq!(dialog.last().max_items, Some(3));

    dialog.answer(std::slice::from_ref(&folder));
    rule.on_node_with_text("Klasör").perform_click();
    rule.wait_for_idle();
    let asked = dialog.last();
    assert!(asked.directory == folder && asked.kind == FileDialogKind::OpenDirectory);
    rule.on_node_with_text("seçilen: 4 bayt 3").assert_exists();
    let _ = std::fs::remove_dir_all(&root);
}

fn main() {
    common::run(&[("file_dialogs_as_filekit_writes_them", file_dialogs_as_filekit_writes_them)]);
}
