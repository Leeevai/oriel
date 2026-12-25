//! What is copied or dragged, in the types that programs on Linux agreed on.

use crate::{Clip, Text};
use oriel_draw::Picture;
use std::{
    borrow::Cow,
    ffi::OsString,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::Path,
};

pub(crate) const FILES: &str = "text/uri-list";
/// What file managers want to know: whether files are copied or moved.
const COPIED_FILES: &str = "x-special/gnome-copied-files";
/// What password managers mark their copies with.
const SECRET: &str = "x-kde-passwordManagerHint";
/// Text, from the best type to the worst.
const TEXTS: [&str; 5] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "STRING",
    "TEXT",
];
/// Text with its formatting.
const STYLES: [&str; 3] = ["text/html", "text/rtf", "application/rtf"];
/// Pictures, from the best type to the worst.
const PICTURES: [&str; 5] = [
    "image/png",
    "image/bmp",
    "image/tiff",
    "image/jpeg",
    "image/webp",
];

/// The type to ask for, of those that are offered.
pub(crate) fn best(offered: &[&str]) -> Option<&'static str> {
    let mut wanted = [FILES].iter().chain(&TEXTS).chain(&PICTURES);
    wanted.find(|kind| has(offered, kind)).copied()
}

/// The best type for text, of those that are offered.
pub(crate) fn best_text(offered: &[&str]) -> Option<&'static str> {
    TEXTS.iter().find(|kind| has(offered, kind)).copied()
}

/// The types with formatting, of those that are offered.
pub(crate) fn styles(offered: &[&str]) -> impl Iterator<Item = &'static str> {
    STYLES.into_iter().filter(|kind| has(offered, kind))
}

/// Whether what is offered is meant to be kept secret.
pub(crate) fn is_secret(offered: &[&str]) -> bool {
    has(offered, SECRET)
}

fn has(offered: &[&str], kind: &str) -> bool {
    offered.contains(&kind)
}

/// Makes sense of bytes of one of the types.
pub(crate) fn read(kind: &str, bytes: Vec<u8>) -> Option<Clip> {
    if kind == FILES {
        let list = String::from_utf8_lossy(&bytes);
        let paths = paths(&list);
        if !paths.is_empty() {
            return Some(Clip::Files(paths));
        }
        // Browsers offer links this way.
        let link = links(&list).next()?.to_owned();
        return Some(Clip::Text(link.into()));
    }
    if kind.starts_with("image/") {
        return picture(kind, bytes);
    }
    let text = if kind == "STRING" {
        // One byte for each of the first 256 characters.
        bytes.iter().map(|&byte| char::from(byte)).collect()
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let text = text.trim_end_matches('\0');
    (!text.is_empty()).then(|| Clip::Text(text.into()))
}

fn picture(kind: &str, bytes: Vec<u8>) -> Option<Clip> {
    if kind == "image/png"
        && let Some((width, height)) = png_size(&bytes)
    {
        return Some(Clip::Image {
            png: bytes,
            width,
            height,
        });
    }
    let picture = Picture::decode(&bytes, usize::MAX)?;
    let pixels = picture.pixels();
    Some(Clip::Image {
        png: pixels.to_png(),
        width: pixels.width() as u32,
        height: pixels.height() as u32,
    })
}

/// The size of a PNG file, from its first bytes.
fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let head = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    let number = |at: usize| {
        let bytes = head.get(at..at + 4)?;
        Some(u32::from_be_bytes(bytes.try_into().ok()?))
    };
    Some((number(8)?, number(12)?))
}

/// The types that something is offered in.
pub(crate) fn offered(clip: &Clip) -> Vec<&str> {
    match clip {
        Clip::Text(Text { styled, .. }) => {
            let styles = styled.iter().map(|(kind, _)| kind.as_str());
            styles.chain(TEXTS).collect()
        }
        Clip::Image { .. } => vec!["image/png"],
        Clip::Files(_) => [FILES, COPIED_FILES].into_iter().chain(TEXTS).collect(),
    }
}

/// Something in one of the types it is offered in.
pub(crate) fn write<'a>(clip: &'a Clip, kind: &str) -> Option<Cow<'a, [u8]>> {
    let text = |text: String| Some(Cow::from(text.into_bytes()));
    let uris = |paths: &[String], end: &str| {
        let uris = paths.iter().map(|path| uri(path) + end);
        uris.collect::<String>()
    };
    match clip {
        Clip::Image { png, .. } => (kind == "image/png").then(|| Cow::from(png)),
        Clip::Files(paths) if kind == FILES => text(uris(paths, "\r\n")),
        Clip::Files(paths) if kind == COPIED_FILES => {
            text(format!("copy\n{}", uris(paths, "\n").trim_end()))
        }
        Clip::Files(paths) if TEXTS.contains(&kind) => text(paths.join("\n")),
        Clip::Text(Text { plain, .. }) if kind == "STRING" => {
            let bytes = plain.chars().map(|c| u8::try_from(c).unwrap_or(b'?'));
            Some(bytes.collect::<Vec<_>>().into())
        }
        Clip::Text(Text { plain, .. }) if TEXTS.contains(&kind) => Some(plain.as_bytes().into()),
        Clip::Text(Text { styled, .. }) => {
            let (_, bytes) = styled.iter().find(|(name, _)| name == kind)?;
            Some(bytes.into())
        }
        _ => None,
    }
}

/// The paths of the files on this computer in a list of links.
pub(crate) fn paths(list: &str) -> Vec<String> {
    links(list).filter_map(path).collect()
}

fn links(list: &str) -> impl Iterator<Item = &str> {
    let lines = list.lines().map(str::trim);
    lines.filter(|line| !line.is_empty() && !line.starts_with('#'))
}

/// The path that a `file:` link leads to.
pub(crate) fn path(link: &str) -> Option<String> {
    let rest = link.strip_prefix("file:")?;
    let path = match rest.strip_prefix("//") {
        // Between them is the name of a computer, which can be left out.
        Some(rest) => &rest[rest.find('/')?..],
        None => rest,
    };
    let bytes = OsString::from_vec(unescape(path.as_bytes()));
    bytes
        .into_string()
        .ok()
        .filter(|path| path.starts_with('/'))
}

/// The `file:` link to a path.
pub(crate) fn uri(path: &str) -> String {
    let mut link = "file://".to_string();
    for &byte in Path::new(path).as_os_str().as_bytes() {
        let plain = byte.is_ascii_alphanumeric() || b"/-._~!$&'()*+,;=:@".contains(&byte);
        if plain {
            link.push(char::from(byte));
        } else {
            link += &format!("%{byte:02X}");
        }
    }
    link
}

/// Bytes in which `%` and two digits stand for others.
fn unescape(text: &[u8]) -> Vec<u8> {
    let digit = |at: usize| {
        let byte = text.get(at).copied()?;
        char::from(byte).to_digit(16)
    };
    let mut bytes = Vec::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        if text[at] == b'%'
            && let (Some(high), Some(low)) = (digit(at + 1), digit(at + 2))
        {
            bytes.push((high * 16 + low) as u8);
            at += 3;
        } else {
            bytes.push(text[at]);
            at += 1;
        }
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use oriel_draw::Pixmap;

    #[test]
    fn links_to_files_become_paths_and_back() {
        for path in ["/home/me/a b.txt", "/tmp/50% off.png", "/tmp/Ünï/#1?.pdf"] {
            let link = uri(path);
            assert!(link.is_ascii() && !link.contains(' '), "{link}");
            assert_eq!(super::path(&link).as_deref(), Some(path));
        }
        assert_eq!(path("file:///a").as_deref(), Some("/a"));
        assert_eq!(path("file://computer/a").as_deref(), Some("/a"));
        assert_eq!(path("file:/a").as_deref(), Some("/a"));
        assert_eq!(path("https://example.org/a"), None);
        assert_eq!(path("file://"), None);
        assert_eq!(path("file:///100%"), Some("/100%".into()), "not an escape");
    }

    #[test]
    fn a_list_can_have_files_or_links() {
        let list = "# from somewhere\r\nfile:///a%20b\r\nfile:///c\r\n";
        let files = Clip::Files(vec!["/a b".into(), "/c".into()]);
        assert_eq!(read(FILES, list.into()), Some(files));
        let link = Clip::Text("https://example.org".into());
        assert_eq!(read(FILES, b"https://example.org\r\n".to_vec()), Some(link));
        assert_eq!(read(FILES, b"\r\n".to_vec()), None);
    }

    #[test]
    fn the_best_type_is_asked_for() {
        let offered = ["TARGETS", "image/png", "text/plain", "UTF8_STRING"];
        assert_eq!(best(&offered), Some("UTF8_STRING"));
        assert_eq!(best(&["text/html", "image/jpeg"]), Some("image/jpeg"));
        assert_eq!(best(&["text/plain", FILES]), Some(FILES));
        assert_eq!(best(&["text/html"]), None);
        assert_eq!(best_text(&["image/png"]), None);
        let styles: Vec<_> = styles(&["text/plain", "text/rtf", "text/html"]).collect();
        assert_eq!(styles, ["text/html", "text/rtf"]);
        assert!(is_secret(&["text/plain", "x-kde-passwordManagerHint"]));
        assert!(!is_secret(&offered));
    }

    #[test]
    fn text_comes_in_two_encodings() {
        let text = |text: &str| Some(Clip::Text(text.into()));
        assert_eq!(read("UTF8_STRING", "é".into()), text("é"));
        assert_eq!(read("STRING", vec![0xE9]), text("é"));
        assert_eq!(read("text/plain", b"end\0".to_vec()), text("end"));
        assert_eq!(read("text/plain", Vec::new()), None);
        let clip = Clip::Text("é→".into());
        assert_eq!(write(&clip, "STRING").unwrap().as_ref(), [0xE9, b'?']);
        assert_eq!(write(&clip, "TEXT").unwrap().as_ref(), "é→".as_bytes());
        assert!(write(&clip, "image/png").is_none());
    }

    #[test]
    fn everything_can_be_had_in_what_it_is_offered_in() {
        let png = Pixmap::from_pixels(3, 2, vec![0xFF11_2233; 6]).to_png();
        let clips = [
            Clip::Text("words".into()),
            Clip::Files(vec!["/a b".into(), "/c".into()]),
            Clip::Image {
                png,
                width: 3,
                height: 2,
            },
        ];
        for clip in clips {
            let kinds = offered(&clip);
            assert!(kinds.iter().all(|kind| write(&clip, kind).is_some()));
            let best = best(&kinds).unwrap();
            let bytes = write(&clip, best).unwrap().into_owned();
            assert_eq!(read(best, bytes), Some(clip));
        }
        let mut text = Text::from("words");
        text.add_styles("text/html", b"<b>words</b>".to_vec());
        text.add_styles("text/rtf", Vec::new());
        let styled = Clip::Text(text);
        assert_eq!(offered(&styled)[..2], ["text/html", TEXTS[0]]);
        let html = write(&styled, "text/html").unwrap();
        assert_eq!(html.as_ref(), b"<b>words</b>");
        assert_eq!(write(&styled, TEXTS[0]).unwrap().as_ref(), b"words");
        assert!(write(&styled, "text/rtf").is_none());
        let files = Clip::Files(vec!["/a b".into(), "/c".into()]);
        let copied = write(&files, COPIED_FILES).unwrap();
        assert_eq!(copied.as_ref(), b"copy\nfile:///a%20b\nfile:///c");
    }

    #[test]
    fn pictures_that_are_damaged_are_left_out() {
        assert_eq!(read("image/png", b"\x89PNG".to_vec()), None);
        assert_eq!(read("image/bmp", vec![1; 40]), None);
    }
}
