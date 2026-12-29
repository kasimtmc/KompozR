//! Versions as SemVer 2.0.0 has them, compared by its precedence (section 11): a release is newer only by it,
//! pre-release identifiers included (`1.0.0-alpha < 1.0.0-alpha.1 < 1.0.0-beta < 1.0.0`), build metadata ignored
//! (`1.0.0+20130313 == 1.0.0`). A tag is a version with an optional `v` before it.

use std::cmp::Ordering;
use std::fmt;

/// A pre-release identifier: digits (compared as numbers, below any other), or letters, digits and `-` (compared in
/// ASCII order).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Identifier {
    Numeric(u64),
    Alphanumeric(String),
}

impl Ord for Identifier {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Identifier::Numeric(a), Identifier::Numeric(b)) => a.cmp(b),
            (Identifier::Numeric(_), Identifier::Alphanumeric(_)) => Ordering::Less,
            (Identifier::Alphanumeric(_), Identifier::Numeric(_)) => Ordering::Greater,
            (Identifier::Alphanumeric(a), Identifier::Alphanumeric(b)) => a.as_bytes().cmp(b.as_bytes()),
        }
    }
}

impl PartialOrd for Identifier {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Identifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Identifier::Numeric(n) => write!(f, "{n}"),
            Identifier::Alphanumeric(s) => f.write_str(s),
        }
    }
}

/// A SemVer 2.0.0 version. Equal and ordered by precedence: its build metadata is kept (and written) but never
/// compared.
#[derive(Clone, Debug)]
pub(crate) struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Vec<Identifier>,
    pub build: Vec<String>,
}

impl Version {
    /// `text` read strictly by SemVer 2.0.0's grammar: `MAJOR.MINOR.PATCH`, numbers without leading zeros, then
    /// `-` and dot-separated pre-release identifiers (numeric ones without leading zeros), then `+` and build
    /// identifiers; nothing else around it.
    pub fn parse(text: &str) -> Result<Version, String> {
        let bad = |why: &str| Err(format!("{text:?} isn't a SemVer version: {why}"));
        let (rest, build) = match text.split_once('+') {
            Some((rest, build)) => (rest, Some(build)),
            None => (text, None),
        };
        let (core, pre) = match rest.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (rest, None),
        };
        let numbers: Vec<&str> = core.split('.').collect();
        if numbers.len() != 3 {
            return bad("not MAJOR.MINOR.PATCH");
        }
        let mut parsed = [0u64; 3];
        for (slot, n) in parsed.iter_mut().zip(&numbers) {
            *slot = match number(n) {
                Some(v) => v,
                None => return bad(&format!("{n:?} isn't a number without leading zeros")),
            };
        }
        fn identifiers(part: &str) -> Option<Vec<&str>> {
            let ids: Vec<&str> = part.split('.').collect();
            ids.iter()
                .all(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
                .then_some(ids)
        }
        let mut pre_ids = Vec::new();
        if let Some(pre) = pre {
            let Some(ids) = identifiers(pre) else { return bad("an empty or malformed pre-release identifier") };
            for id in ids {
                if id.bytes().all(|b| b.is_ascii_digit()) {
                    match number(id) {
                        Some(n) => pre_ids.push(Identifier::Numeric(n)),
                        None => return bad(&format!("the numeric identifier {id:?} has a leading zero")),
                    }
                } else {
                    pre_ids.push(Identifier::Alphanumeric(id.to_string()));
                }
            }
        }
        let mut build_ids = Vec::new();
        if let Some(build) = build {
            let Some(ids) = identifiers(build) else { return bad("an empty or malformed build identifier") };
            build_ids = ids.into_iter().map(String::from).collect();
        }
        Ok(Version { major: parsed[0], minor: parsed[1], patch: parsed[2], pre: pre_ids, build: build_ids })
    }

    /// A release's tag as a version: `v1.2.0`, `V1.2.0` or `1.2.0`.
    pub fn from_tag(tag: &str) -> Result<Version, String> {
        let text = tag.strip_prefix(['v', 'V']).unwrap_or(tag);
        Version::parse(text).map_err(|_| format!("the tag {tag:?} isn't a version (SemVer, a `v` before it or not)"))
    }

    /// Whether it is a pre-release (`1.0.0-rc.1`).
    pub fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }
}

/// A number of a version: digits, no leading zero (but `0` itself), in range.
fn number(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) || (text.len() > 1 && text.starts_with('0')) {
        return None;
    }
    text.parse().ok()
}

impl Ord for Version {
    /// SemVer's precedence: the numbers, then a pre-release below its release, then the identifiers one by one (a
    /// longer list above a shorter one it starts with); the build metadata left out.
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch)).then_with(|| {
            match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.pre.cmp(&other.pre),
            }
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Version {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Version {}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        for (i, id) in self.pre.iter().enumerate() {
            write!(f, "{}{id}", if i == 0 { '-' } else { '.' })?;
        }
        if !self.build.is_empty() {
            write!(f, "+{}", self.build.join("."))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn semvers_own_precedence_examples() {
        // SemVer 2.0.0 section 11's examples, in order.
        let ordered = [
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
            "2.0.0",
            "2.1.0",
            "2.1.1",
        ];
        for pair in ordered.windows(2) {
            assert!(v(pair[0]) < v(pair[1]), "{} < {}", pair[0], pair[1]);
            assert!(v(pair[1]) > v(pair[0]));
        }
        // Numbers compared as numbers, not as text.
        assert!(v("1.10.0") > v("1.9.0"));
        assert!(v("0.2.10") > v("0.2.9"));
        // Build metadata ignored in precedence (and kept in the text).
        assert_eq!(v("1.0.0+20130313144700"), v("1.0.0"));
        assert_eq!(v("1.0.0-beta+exp.sha.5114f85"), v("1.0.0-beta"));
        assert_eq!(v("1.0.0-beta+exp.sha.5114f85").to_string(), "1.0.0-beta+exp.sha.5114f85");
        assert!(v("1.0.0-rc.1").is_prerelease() && !v("1.0.0").is_prerelease());
        // Hyphens are letters of an identifier.
        assert!(v("1.0.0-x-y") > v("1.0.0-x"));
        assert!(v("1.0.0-0.3.7") < v("1.0.0-x.7.z.92"));
    }

    #[test]
    fn tags_and_bad_versions() {
        assert_eq!(Version::from_tag("v0.2.0").unwrap(), v("0.2.0"));
        assert_eq!(Version::from_tag("V1.2.3-rc.1").unwrap(), v("1.2.3-rc.1"));
        assert_eq!(Version::from_tag("1.2.3").unwrap(), v("1.2.3"));
        for bad in [
            "",
            "1",
            "1.0",
            "1.0.0.0",
            "01.0.0",
            "1.00.0",
            "1.0.0-",
            "1.0.0-01",
            "1.0.0-a..b",
            "1.0.0+",
            "1.0.0+a..b",
            "1.0.0 ",
            " 1.0.0",
            "1.0.0-beta_1",
            "a.b.c",
            "-1.0.0",
            "1.0.0-é",
            "99999999999999999999.0.0",
        ] {
            assert!(Version::parse(bad).is_err(), "{bad:?}");
        }
        for bad in ["vv1.0.0", "release-1.0.0", "v1.0", "latest"] {
            assert!(Version::from_tag(bad).is_err(), "{bad:?}");
        }
    }
}
