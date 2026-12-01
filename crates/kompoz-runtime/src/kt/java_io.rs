//! `java.io.File` as Kotlin/JVM code writes a file's path ([`JavaFile`]): what Compose Desktop's `Font(File(…))`
//! takes, and the questions a program asks of a path (`exists()`, `isFile`, `name`) and kotlin.io's reads of it
//! (`readText()`, `readBytes()`). A path where the platform has no files (the web) exists nowhere.

use std::path::{Path, PathBuf};

/// A path of a file or directory (Java's `java.io.File`): the name of one, which may not exist. Kotlin's `File` in a
/// file importing `java.io.File`.
///
/// Kotlin: `java.io.File`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct JavaFile {
    path: PathBuf,
}

impl JavaFile {
    /// Java's `File(pathname)`.
    /// Kotlin: `JavaFile(pathname: String)`
    pub fn new(pathname: &str) -> JavaFile {
        JavaFile { path: PathBuf::from(pathname) }
    }
    /// The path `child` in the directory `parent` (Java's `File(parent, child)`).
    /// Kotlin: `JavaFile(parent: String, child: String)`
    pub fn in_dir(parent: &str, child: &str) -> JavaFile {
        JavaFile { path: Path::new(parent).join(child) }
    }
    /// Whether a file or directory is there (Java's `exists()`).
    pub fn exists(&self) -> bool {
        self.path.exists()
    }
    /// Whether a plain file is there (Java's `isFile`).
    pub fn is_file(&self) -> bool {
        self.path.is_file()
    }
    /// Whether a directory is there (Java's `isDirectory`).
    pub fn is_directory(&self) -> bool {
        self.path.is_dir()
    }
    /// The path as given (Java's `path`).
    pub fn path(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }
    /// Its last part (Java's `name`).
    pub fn name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }
    /// The path from the file system's root (Java's `absolutePath`).
    pub fn absolute_path(&self) -> String {
        std::path::absolute(&self.path).unwrap_or_else(|_| self.path.clone()).to_string_lossy().into_owned()
    }
    /// Its bytes (kotlin.io's `readBytes()`); one that can't be read throws (here panics), as Kotlin's.
    pub fn read_bytes(&self) -> Vec<u8> {
        std::fs::read(&self.path)
            .unwrap_or_else(|e| super::panic_kt("java.io.IOException", &format!("{}: {e}", self.path())))
    }
    /// Its text as UTF-8 (kotlin.io's `readText()`); one that can't be read throws (here panics), as Kotlin's.
    pub fn read_text(&self) -> String {
        String::from_utf8_lossy(&self.read_bytes()).into_owned()
    }
    /// Its path as Rust's.
    pub fn to_path_buf(&self) -> PathBuf {
        self.path.clone()
    }
}

impl From<JavaFile> for PathBuf {
    fn from(f: JavaFile) -> PathBuf {
        f.path
    }
}

impl std::fmt::Display for JavaFile {
    /// Java's `toString()`: the path.
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.path())
    }
}
