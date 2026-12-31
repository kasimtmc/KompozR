//! Mode bits as `chmod` changes them: an octal mode, or its symbolic clauses (`u+x,go-w`, `a=rX`, `g=u`), and as
//! `ls -l` writes them (`rwxr-xr-x`).

use crate::PermissionsError;

/// Who a clause is of: the owner (`u`), the group (`g`), the others (`o`); `a` (or none) all of them.
const USER: u32 = 0o4700;
const GROUP: u32 = 0o2070;
const OTHERS: u32 = 0o1007;
const ALL: u32 = 0o7777;

/// One operation of a symbolic clause: `+`, `-` or `=` with what it gives.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Operation {
    op: u8,
    /// `r` `w` `x` `s` `t` as bits of every class.
    bits: u32,
    /// `X`: execute where it is a folder, or some class may execute it already.
    exec_if: bool,
    /// `u`, `g` or `o`: that class's bits now, copied (0 none).
    copy: u8,
}

/// A symbolic clause: who (a mask of the bits it touches) and what is done.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct Clause {
    who: u32,
    operations: Vec<Operation>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Edit {
    Keep,
    Set(u32),
    Bits { add: u32, remove: u32 },
    Symbolic(Vec<Clause>),
}

/// A change of a file's mode bits, as `chmod` makes it: a mode set whole (`0o644`), bits added or taken away, or
/// chmod's symbolic clauses ([`ModeEdit::parse`]); applied by [`ModeEdit::apply`] to a mode, for a file or a folder
/// (`X` gives execute to folders).
///
/// Kotlin: `ModeEdit.parse("u+rwX,go-w")`, `ModeEdit.set(420u)`, `ModeEdit.add(73u)`, `ModeEdit.unchanged()`.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ModeEdit(Edit);

impl Default for ModeEdit {
    fn default() -> ModeEdit {
        ModeEdit::unchanged()
    }
}

impl ModeEdit {
    /// No change.
    pub fn unchanged() -> ModeEdit {
        ModeEdit(Edit::Keep)
    }

    /// The mode set to `mode` (its permission bits, setuid, setgid and sticky: `0o7777` of it).
    pub fn set(mode: u32) -> ModeEdit {
        ModeEdit(Edit::Set(mode & ALL))
    }

    /// The bits `bits` added (`0o111`: everyone may execute).
    pub fn add(bits: u32) -> ModeEdit {
        ModeEdit(Edit::Bits { add: bits & ALL, remove: 0 })
    }

    /// The bits `bits` taken away (`0o022`: no one but the owner may write).
    pub fn remove(bits: u32) -> ModeEdit {
        ModeEdit(Edit::Bits { add: 0, remove: bits & ALL })
    }

    /// A mode as `chmod` takes it: octal (`755`, `0644`, `4755`) or symbolic clauses separated by commas, each
    /// `[ugoa]*` then operations `+`, `-` or `=` with `rwxXst` or one of `ugo` (that class's bits copied):
    /// `u+x`, `go-w`, `a=rX`, `g=u`, `+t`. A clause without `ugoa` is of all (as `a`: the umask isn't applied).
    /// Anything else is [`PermissionsError::InvalidMode`].
    pub fn parse(text: &str) -> Result<ModeEdit, PermissionsError> {
        let text = text.trim();
        let invalid = || PermissionsError::InvalidMode(text.to_string());
        if text.is_empty() {
            return Err(invalid());
        }
        if text.bytes().all(|b| b.is_ascii_digit()) {
            if text.len() > 5 || text.bytes().any(|b| b > b'7') {
                return Err(invalid());
            }
            let mode = u32::from_str_radix(text, 8).map_err(|_| invalid())?;
            return if mode > ALL { Err(invalid()) } else { Ok(ModeEdit(Edit::Set(mode))) };
        }
        let mut clauses = Vec::new();
        for part in text.split(',') {
            let bytes = part.as_bytes();
            let mut i = 0;
            let mut who = 0;
            while i < bytes.len() && matches!(bytes[i], b'u' | b'g' | b'o' | b'a') {
                who |= match bytes[i] {
                    b'u' => USER,
                    b'g' => GROUP,
                    b'o' => OTHERS,
                    _ => ALL,
                };
                i += 1;
            }
            if who == 0 {
                who = ALL;
            }
            let mut operations = Vec::new();
            while i < bytes.len() {
                let op = bytes[i];
                if !matches!(op, b'+' | b'-' | b'=') {
                    return Err(invalid());
                }
                i += 1;
                let mut operation = Operation { op, bits: 0, exec_if: false, copy: 0 };
                if i < bytes.len() && matches!(bytes[i], b'u' | b'g' | b'o') {
                    operation.copy = bytes[i];
                    i += 1;
                } else {
                    while i < bytes.len() && matches!(bytes[i], b'r' | b'w' | b'x' | b'X' | b's' | b't') {
                        match bytes[i] {
                            b'r' => operation.bits |= 0o444,
                            b'w' => operation.bits |= 0o222,
                            b'x' => operation.bits |= 0o111,
                            b'X' => operation.exec_if = true,
                            b's' => operation.bits |= 0o6000,
                            _ => operation.bits |= 0o1000,
                        }
                        i += 1;
                    }
                }
                operations.push(operation);
            }
            if operations.is_empty() {
                return Err(invalid());
            }
            clauses.push(Clause { who, operations });
        }
        Ok(ModeEdit(Edit::Symbolic(clauses)))
    }

    /// Whether it changes nothing.
    pub fn is_unchanged(&self) -> bool {
        self.0 == Edit::Keep
    }

    /// The mode `mode` changed by this edit, for a folder where `is_folder` (the file-type bits of `mode` are kept).
    pub fn apply(&self, mode: u32, is_folder: bool) -> u32 {
        let kind = mode & !ALL;
        let mut bits = mode & ALL;
        match &self.0 {
            Edit::Keep => {}
            Edit::Set(m) => bits = *m,
            Edit::Bits { add, remove } => bits = (bits | add) & !remove,
            Edit::Symbolic(clauses) => {
                for clause in clauses {
                    for operation in &clause.operations {
                        let mut given = operation.bits;
                        if operation.exec_if && (is_folder || bits & 0o111 != 0) {
                            given |= 0o111;
                        }
                        if operation.copy != 0 {
                            let class = match operation.copy {
                                b'u' => (bits >> 6) & 7,
                                b'g' => (bits >> 3) & 7,
                                _ => bits & 7,
                            };
                            given |= class * 0o111;
                        }
                        let given = given & clause.who;
                        bits = match operation.op {
                            b'+' => bits | given,
                            b'-' => bits & !given,
                            // (`=`: the clause's classes' permission bits replaced; a folder keeps its setuid and
                            // setgid unless they are said, as chmod does)
                            _ => {
                                let mut cleared = clause.who;
                                if is_folder {
                                    cleared &= !0o6000;
                                }
                                (bits & !cleared) | given
                            }
                        };
                    }
                }
            }
        }
        kind | bits
    }
}

/// A mode's permission bits as `ls -l` writes them, nine letters: `rwxr-xr-x`; setuid and setgid an `s` in the
/// owner's or the group's execute place (`S` where that class can't execute), the sticky bit a `t` in the others'
/// (`T`).
///
/// Kotlin: `modeToString(mode: UInt): String`
pub fn mode_to_string(mode: u32) -> String {
    let mut out = String::with_capacity(9);
    for (shift, special, letter) in [(6, 0o4000, 's'), (3, 0o2000, 's'), (0, 0o1000, 't')] {
        let class = (mode >> shift) & 7;
        out.push(if class & 4 != 0 { 'r' } else { '-' });
        out.push(if class & 2 != 0 { 'w' } else { '-' });
        out.push(match (class & 1 != 0, mode & special != 0) {
            (true, true) => letter,
            (false, true) => letter.to_ascii_uppercase(),
            (true, false) => 'x',
            (false, false) => '-',
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(text: &str) -> ModeEdit {
        ModeEdit::parse(text).unwrap()
    }

    #[test]
    fn octal_modes_are_set_whole() {
        assert_eq!(edit("755").apply(0o100644, false), 0o100755, "the file type's bits are kept");
        assert_eq!(edit("0644").apply(0o777, false), 0o644);
        assert_eq!(edit("4755").apply(0o644, false), 0o4755);
        assert_eq!(edit("0").apply(0o777, false), 0);
        for bad in ["", "8", "0o755", "777777", "u+q", "u", "+,", "ux", "a+x,"] {
            assert_eq!(ModeEdit::parse(bad), Err(PermissionsError::InvalidMode(bad.into())), "{bad}");
        }
    }

    #[test]
    fn symbolic_clauses_change_their_classes_bits() {
        assert_eq!(edit("u+x").apply(0o644, false), 0o744);
        assert_eq!(edit("go-w").apply(0o666, false), 0o644);
        assert_eq!(edit("a=r").apply(0o777, false), 0o444);
        assert_eq!(edit("=rw").apply(0o700, false), 0o666, "no class is all of them");
        assert_eq!(edit("u=rwx,g=rx,o=").apply(0o000, false), 0o750);
        assert_eq!(edit("ug+rw,o-rwx").apply(0o604, false), 0o660);
        assert_eq!(edit("u+x,u-w").apply(0o644, false), 0o544, "clauses one after another");
        assert_eq!(edit("u+x-w").apply(0o644, false), 0o544, "operations one after another");
        assert_eq!(edit("g=u").apply(0o640, false), 0o660, "a class's bits copied");
        assert_eq!(edit("o+g").apply(0o650, false), 0o655);
    }

    #[test]
    fn big_x_gives_execute_to_folders_and_programs_only() {
        assert_eq!(edit("a+rX").apply(0o600, false), 0o644, "a file no one executes");
        assert_eq!(edit("a+rX").apply(0o700, false), 0o755, "a program");
        assert_eq!(edit("a+rX").apply(0o700, true), 0o755);
        assert_eq!(edit("a+rX").apply(0o600, true), 0o755, "a folder");
    }

    #[test]
    fn setuid_setgid_and_sticky_bits() {
        assert_eq!(edit("u+s").apply(0o755, false), 0o4755);
        assert_eq!(edit("g+s").apply(0o755, true), 0o2755);
        assert_eq!(edit("o+s").apply(0o755, false), 0o755, "the others have no s");
        assert_eq!(edit("+t").apply(0o777, true), 0o1777);
        assert_eq!(edit("u-s").apply(0o4755, false), 0o755);
        assert_eq!(edit("a=rx").apply(0o2775, true), 0o2555, "a folder keeps its setgid under =");
        assert_eq!(edit("a=rx").apply(0o4775, false), 0o555, "a file doesn't");
    }

    #[test]
    fn bits_are_added_and_taken_away() {
        assert_eq!(ModeEdit::add(0o111).apply(0o644, false), 0o755);
        assert_eq!(ModeEdit::remove(0o022).apply(0o777, false), 0o755);
        assert_eq!(ModeEdit::set(0o100640).apply(0o777, false), 0o640, "only the permission bits are set");
        assert_eq!(ModeEdit::unchanged().apply(0o100640, false), 0o100640);
        assert!(ModeEdit::default().is_unchanged());
    }

    #[test]
    fn modes_are_written_as_ls_does() {
        assert_eq!(mode_to_string(0o755), "rwxr-xr-x");
        assert_eq!(mode_to_string(0o100644), "rw-r--r--");
        assert_eq!(mode_to_string(0o000), "---------");
        assert_eq!(mode_to_string(0o4755), "rwsr-xr-x");
        assert_eq!(mode_to_string(0o4644), "rwSr--r--");
        assert_eq!(mode_to_string(0o2750), "rwxr-s---");
        assert_eq!(mode_to_string(0o1777), "rwxrwxrwt");
        assert_eq!(mode_to_string(0o1776), "rwxrwxrwT");
    }
}
