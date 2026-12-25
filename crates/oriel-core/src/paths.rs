//! Small helpers for paths that arrive as strings from the platform layer.

/// The last component of a path, accepting both `/` and `\` separators.
pub fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\'])
        .find(|s| !s.is_empty())
        .unwrap_or(path)
        .to_string()
}

/// The extension of a path in lower case, without the dot.
pub fn extension(path: &str) -> Option<String> {
    let name = file_name(path);
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.is_empty() || ext.is_empty() {
        return None;
    }
    Some(ext.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names() {
        assert_eq!(file_name("/a/b/c.txt"), "c.txt");
        assert_eq!(file_name("C:\\x\\y.doc"), "y.doc");
        assert_eq!(file_name("/a/b/"), "b");
        assert_eq!(file_name("plain"), "plain");
        assert_eq!(file_name(""), "");
    }

    #[test]
    fn extensions() {
        assert_eq!(extension("/a/b/Report.PDF").as_deref(), Some("pdf"));
        assert_eq!(extension("archive.tar.gz").as_deref(), Some("gz"));
        assert_eq!(extension(".bashrc"), None);
        assert_eq!(extension("noext"), None);
        assert_eq!(extension("trailing."), None);
    }
}
