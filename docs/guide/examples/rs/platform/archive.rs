use kompoz::archive::ops::{Observer, Progress, Silent};
use kompoz::archive::{Archive, CreateOptions, ExtractOptions, Format, create};
use std::cell::Cell;

// A folder of an archive as a file manager lists it: each entry's name and size, a folder's with a slash.
pub fn archive_listing(path: &str, folder: &str) -> String {
    let archive = Archive::open(path).unwrap();
    let names: Vec<String> = archive
        .list(folder)
        .iter()
        .map(|entry| {
            let name = entry.path.rsplit('/').next().unwrap_or_default();
            if archive.list(&entry.path).is_empty() { format!("{name} {}", entry.size) } else { format!("{name}/") }
        })
        .collect();
    names.join(", ")
}

// One file of it read.
pub fn archive_text(path: &str, file: &str) -> String {
    String::from_utf8(Archive::open(path).unwrap().read_file(file).unwrap()).unwrap()
}

// What a progress bar shows: the bytes written of all.
#[derive(Default)]
pub struct ArchiveProgress {
    pub done: Cell<u64>,
    pub total: Cell<u64>,
}

impl Observer for ArchiveProgress {
    fn progress(&self, progress: &Progress) {
        self.done.set(progress.bytes_done);
        self.total.set(progress.bytes_total);
    }
}

// A folder of it unpacked under its own name, a name taken kept beside ("share (2)").
pub fn unpack_archive_folder(path: &str, folder: &str, into: &str) -> String {
    let archive = Archive::open(path).unwrap();
    let bar = ArchiveProgress::default();
    let report = archive.extract(&[folder], into, &ExtractOptions::default(), &bar).unwrap();
    format!("{} placed, {} of {} bytes", report.placed.len(), bar.done.get(), bar.total.get())
}

// A folder packed into a .tar.zst where this build writes one.
pub fn pack_folder(folder: &str, target: &str) -> String {
    if !Format::TarZst.can_create() {
        return "no .tar.zst here".to_string();
    }
    let report = create(&[folder], target, Format::TarZst, &CreateOptions::default().with_level(9), &Silent);
    format!("{} made", report.unwrap().placed.len())
}
