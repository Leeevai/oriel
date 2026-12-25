//! How files are shown on more than one page.

use oriel_draw::Icon;

/// What showing a file in the file manager is called here.
pub(crate) const REVEAL: &str = if cfg!(target_os = "macos") {
    "Show in Finder"
} else if cfg!(windows) {
    "Show in Explorer"
} else {
    "Show in its folder"
};

/// The icon for a file with this name.
pub(crate) fn icon(name: &str) -> Icon {
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    match extension.to_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "heic" | "svg" | "bmp" | "tif" | "tiff"
        | "psd" | "raw" => Icon::Image,
        "mp4" | "mov" | "mkv" | "avi" | "webm" | "m4v" => Icon::FilmStrip,
        "mp3" | "m4a" | "flac" | "wav" | "aac" | "ogg" | "opus" | "aiff" => Icon::MusicNote,
        "txt" | "md" | "rtf" | "doc" | "docx" | "pdf" | "pages" | "odt" | "epub" => Icon::FileText,
        "xls" | "xlsx" | "csv" | "numbers" | "ods" => Icon::ChartBar,
        "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "c" | "h" | "cpp" | "go" | "java" | "kt"
        | "swift" | "rb" | "php" | "sh" | "html" | "css" | "json" | "toml" | "yml" | "yaml" => {
            Icon::Code
        }
        "zip" | "tar" | "gz" | "xz" | "7z" | "dmg" | "rar" | "iso" => Icon::Stack,
        "app" | "exe" | "msi" | "deb" | "rpm" | "appimage" => Icon::AppWindow,
        _ => Icon::File,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_follow_the_kind_of_file() {
        for (name, expected) in [
            ("photo.JPG", Icon::Image),
            ("notes.txt", Icon::FileText),
            ("song.mp3", Icon::MusicNote),
            ("main.rs", Icon::Code),
            ("archive.tar.gz", Icon::Stack),
            ("thing", Icon::File),
            (".zip", Icon::Stack),
            ("rs", Icon::File),
        ] {
            assert_eq!(icon(name), expected, "{name}");
        }
    }
}
