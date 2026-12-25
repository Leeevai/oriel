//! Newer versions of Oriel, for whoever wants to hear of them.

use crate::VERSION;

/// What is known about newer versions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Versions {
    /// The newest version, if this is an older one.
    pub newer: Option<String>,
    /// What came of looking for one.
    pub search: Search,
    /// What brings this Oriel up to date in a terminal, where something does.
    pub command: Option<&'static str>,
}

/// What came of looking for a newer version.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Search {
    /// Nobody has looked since the start.
    #[default]
    Never,
    /// There is no answer yet.
    Running,
    /// There was one.
    Done,
    /// There was none, for this reason.
    Failed(String),
}

/// Why nobody knows which version is the newest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lost {
    /// Nobody could be asked, for this reason.
    Unreached(String),
    /// The answer does not say it.
    Unclear,
}

impl Versions {
    /// Takes in which version is the newest.
    pub fn learn(&mut self, newest: String) {
        self.newer = is_newer(&newest, VERSION).then_some(newest);
    }

    /// Takes in what came of looking for it.
    pub fn hear(&mut self, newest: Result<String, Lost>) {
        self.search = match newest {
            Ok(newest) => {
                self.learn(newest);
                Search::Done
            }
            // What was known before is still true.
            Err(Lost::Unreached(reason)) => Search::Failed(reason),
            Err(Lost::Unclear) => Search::Failed("The answer names no version".into()),
        };
    }
}

/// The numbers in a version such as `0.10.2`, which are all that it may have.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.');
    let mut next = || {
        let part = parts.next()?;
        let is_number = part.bytes().all(|byte| byte.is_ascii_digit());
        is_number.then(|| part.parse().ok()).flatten()
    };
    let numbers = [next()?, next()?, next()?];
    parts.next().is_none().then_some(numbers)
}

/// Whether a version came after another one.
pub fn is_newer(version: &str, than: &str) -> bool {
    match (numbers(version), numbers(than)) {
        (Some(version), Some(than)) => version > than,
        _ => false,
    }
}

/// The version that a link to a release is about: `…/releases/tag/v0.10.2`.
pub fn of_release(link: &str) -> Option<String> {
    let (_, tag) = link.trim().rsplit_once("/releases/tag/")?;
    let version = tag.strip_prefix('v')?;
    numbers(version).map(|_| version.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_by_their_numbers() {
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0.0", "0.99.0"));
        assert!(!is_newer("0.3.0", "0.3.0"));
        assert!(!is_newer("0.2.9", "0.3.0"));
        for odd in ["", "1", "1.2", "1.2.3.4", "1.2.x", "+1.2.3", "1.2.3-beta"] {
            assert!(!is_newer(odd, "0.0.1"), "{odd}");
        }
    }

    #[test]
    fn a_release_says_its_version() {
        let place = "https://github.com/Leeevai/oriel/releases";
        let version = |end: &str| of_release(&format!("{place}{end}"));
        assert_eq!(version("/tag/v0.10.2\r").as_deref(), Some("0.10.2"));
        for other in ["", "/tag/", "/tag/v", "/tag/nightly", "/tag/v1.2.3;ls"] {
            assert_eq!(version(other), None, "{other}");
        }
    }

    #[test]
    fn what_was_found_stays_when_there_is_no_answer() {
        let mut versions = Versions::default();
        versions.hear(Ok(VERSION.into()));
        assert_eq!(
            (versions.newer.as_ref(), &versions.search),
            (None, &Search::Done)
        );
        versions.hear(Ok("999.0.0".into()));
        assert_eq!(versions.newer.as_deref(), Some("999.0.0"));
        versions.hear(Err(Lost::Unreached("Nobody is there".into())));
        assert_eq!(versions.newer.as_deref(), Some("999.0.0"));
        assert_eq!(versions.search, Search::Failed("Nobody is there".into()));
    }
}
