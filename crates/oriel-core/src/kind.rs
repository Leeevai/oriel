//! What something that was copied is: a link, a colour, some code or just words.

use crate::clipboard::ClipContent;

/// What something that was copied is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Words,
    /// An address on the web or inside another application.
    Link,
    Email,
    Phone,
    /// A colour, as red, green, blue and opacity.
    Color([u8; 4]),
    Number,
    Code,
    /// The place of a file or folder, as text.
    Path,
    Picture,
    Files,
}

/// Kinds that are looked for together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    Text,
    Links,
    Code,
    Colors,
    Pictures,
    Files,
}

impl Group {
    pub const ALL: [Self; 6] = [
        Self::Text,
        Self::Links,
        Self::Code,
        Self::Colors,
        Self::Pictures,
        Self::Files,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Links => "Links",
            Self::Code => "Code",
            Self::Colors => "Colours",
            Self::Pictures => "Pictures",
            Self::Files => "Files",
        }
    }
}

/// A longer text is judged by this many characters at its beginning.
const ENOUGH: usize = 2000;

impl Kind {
    pub fn of(content: &ClipContent) -> Self {
        match content {
            ClipContent::Text { text, .. } => Self::of_text(text),
            ClipContent::Image { .. } => Self::Picture,
            ClipContent::Files { .. } => Self::Files,
        }
    }

    pub fn of_text(text: &str) -> Self {
        let text = text.trim_start();
        let end = text.char_indices().nth(ENOUGH).map_or(text.len(), |c| c.0);
        let text = text[..end].trim_end();
        if let Some(color) = color(text) {
            Self::Color(color)
        } else if is_link(text) {
            Self::Link
        } else if is_email(text) {
            Self::Email
        } else if is_phone(text) {
            Self::Phone
        } else if is_number(text) {
            Self::Number
        } else if is_path(text) {
            Self::Path
        } else if is_code(text) {
            Self::Code
        } else {
            Self::Words
        }
    }

    pub const fn group(self) -> Group {
        match self {
            Self::Words | Self::Phone | Self::Number => Group::Text,
            Self::Link | Self::Email => Group::Links,
            Self::Code => Group::Code,
            Self::Color(_) => Group::Colors,
            Self::Picture => Group::Pictures,
            Self::Files | Self::Path => Group::Files,
        }
    }
}

/// Reads a colour as it is written in style sheets: `#1e90ff`, `rgb(30, 144, 255)`
/// or `hsl(210, 100%, 56%)`.
pub fn color(text: &str) -> Option<[u8; 4]> {
    let text = text.trim();
    if text.len() > 48 {
        return None;
    }
    if let Some(digits) = text.strip_prefix('#') {
        return hex_color(digits);
    }
    let (name, rest) = text.strip_suffix(')')?.split_once('(')?;
    let parts: Vec<&str> = rest
        .split([',', ' ', '/'])
        .filter(|part| !part.is_empty())
        .collect();
    if !(3..=4).contains(&parts.len()) {
        return None;
    }
    let alpha = match parts.get(3) {
        Some(part) => channel(part, 1.0)?,
        None => 255,
    };
    match name.trim().to_ascii_lowercase().as_str() {
        "rgb" | "rgba" => Some([
            channel(parts[0], 255.0)?,
            channel(parts[1], 255.0)?,
            channel(parts[2], 255.0)?,
            alpha,
        ]),
        "hsl" | "hsla" => {
            let hue: f32 = parts[0].trim_end_matches("deg").parse().ok()?;
            let share = |part: &str| part.strip_suffix('%')?.parse::<f32>().ok();
            let [r, g, b] = from_hsl(hue, share(parts[1])? / 100.0, share(parts[2])? / 100.0);
            Some([r, g, b, alpha])
        }
        _ => None,
    }
}

fn hex_color(digits: &str) -> Option<[u8; 4]> {
    let digits: Vec<u8> = digits
        .chars()
        .map(|c| c.to_digit(16).map(|digit| digit as u8))
        .collect::<Option<_>>()?;
    match digits.len() {
        // "#123" is more often the number of something than a colour.
        3 | 4 if digits.iter().any(|&digit| digit > 9) => {
            let twice = |i: usize| digits.get(i).map_or(255, |digit| digit * 17);
            Some([twice(0), twice(1), twice(2), twice(3)])
        }
        6 | 8 => {
            let pair = |i: usize| match digits.get(2 * i..2 * i + 2) {
                Some(pair) => pair[0] * 16 + pair[1],
                None => 255,
            };
            Some([pair(0), pair(1), pair(2), pair(3)])
        }
        _ => None,
    }
}

/// One part of a colour, as a share of `whole` or in percent.
fn channel(part: &str, whole: f32) -> Option<u8> {
    let share = match part.strip_suffix('%') {
        Some(percent) => percent.parse::<f32>().ok()? / 100.0,
        None => part.parse::<f32>().ok()? / whole,
    };
    (0.0..=1.0)
        .contains(&share)
        .then(|| (share * 255.0).round() as u8)
}

fn from_hsl(hue: f32, saturation: f32, lightness: f32) -> [u8; 3] {
    let reach = saturation * lightness.min(1.0 - lightness);
    [0.0, 8.0, 4.0].map(|offset| {
        let k = (offset + hue.rem_euclid(360.0) / 30.0) % 12.0;
        let value = lightness - reach * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0);
        (value.clamp(0.0, 1.0) * 255.0).round() as u8
    })
}

fn is_link(text: &str) -> bool {
    if text.is_empty() || text.contains(char::is_whitespace) {
        return false;
    }
    if let Some((scheme, rest)) = text.split_once("://") {
        return !rest.is_empty()
            && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    }
    // Without a scheme there has to be something after the host. "notes.md" could
    // be a host, but hardly ever is.
    let (host, rest) = text.split_once('/').unwrap_or((text, ""));
    is_host(host) && (!rest.is_empty() || host.starts_with("www."))
}

/// Whether this could be the name of a computer on the internet.
pub(crate) fn is_host(host: &str) -> bool {
    let labels: Vec<&str> = host.split('.').collect();
    let good = |label: &&str| {
        !label.is_empty()
            && label
                .chars()
                .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
    };
    labels.len() > 1
        && labels.iter().all(good)
        && labels
            .last()
            .is_some_and(|last| last.len() > 1 && last.chars().all(char::is_alphabetic))
}

/// A link without its scheme, split into the host and what comes after it.
pub fn link_parts(link: &str) -> (&str, &str) {
    let link = link.trim();
    let rest = match link.split_once("://") {
        Some(("http" | "https", rest)) => rest.strip_prefix("www.").unwrap_or(rest),
        _ => link,
    };
    let start = rest.find("://").map_or(0, |at| at + 3);
    let end = rest[start..]
        .find(['/', '?', '#'])
        .map_or(rest.len(), |at| start + at);
    let (host, path) = rest.split_at(end);
    (host, if path == "/" { "" } else { path })
}

pub(crate) fn is_email(text: &str) -> bool {
    let text = text.strip_prefix("mailto:").unwrap_or(text);
    let Some((name, host)) = text.split_once('@') else {
        return false;
    };
    let good = |c: char| c.is_alphanumeric() || "._%+-".contains(c);
    !name.is_empty() && name.chars().all(good) && is_host(host)
}

fn is_phone(text: &str) -> bool {
    let digits = text.chars().filter(char::is_ascii_digit).count();
    let international = text.starts_with('+');
    let marks = if international { " -()." } else { " -()" };
    let good = |c: char| c.is_ascii_digit() || marks.contains(c);
    let apart = text.contains([' ', '-']);
    (7..=15).contains(&digits)
        && text.trim_start_matches('+').chars().all(good)
        && (international || apart && (digits >= 10 || text.starts_with('(')))
}

fn is_number(text: &str) -> bool {
    let hexadecimal = text.strip_prefix("0x").is_some_and(|digits| {
        !digits.is_empty() && digits.chars().all(|digit| digit.is_ascii_hexdigit())
    });
    let plain = text.trim_start_matches(['+', '-', '$', '€', '£', '¥', ' ']);
    let plain = plain.trim_end_matches(['%', '$', '€', '£', '¥', ' ']);
    hexadecimal
        || text.chars().count() <= 32
            && plain.starts_with(|c: char| c.is_ascii_digit() || c == '.')
            && plain.contains(|c: char| c.is_ascii_digit())
            && plain
                .chars()
                .all(|c| c.is_ascii_digit() || ".,' _\u{a0}\u{202f}".contains(c))
}

fn is_path(text: &str) -> bool {
    let mut chars = text.chars();
    let start: [Option<char>; 3] = [chars.next(), chars.next(), chars.next()];
    let starts = match start {
        [Some('/'), Some(next), _] => !next.is_whitespace() && !"/*".contains(next),
        [Some('~'), Some('/'), _] | [Some('\\'), Some('\\'), Some(_)] => true,
        [Some(drive), Some(':'), Some('\\' | '/')] => drive.is_ascii_alphabetic(),
        _ => false,
    };
    starts && !text.contains('\n') && text.len() <= 1024
}

/// Commands that start a line in a terminal, and hardly ever a sentence.
const COMMANDS: &[&str] = &[
    "git",
    "npm",
    "npx",
    "pnpm",
    "yarn",
    "cargo",
    "rustup",
    "brew",
    "sudo",
    "curl",
    "wget",
    "ssh",
    "scp",
    "docker",
    "kubectl",
    "pip",
    "pip3",
    "python3",
    "chmod",
    "mkdir",
    "apt-get",
    "systemctl",
];

/// How lines of code begin.
const BEGINNINGS: &[&str] = &[
    "fn ",
    "pub ",
    "let ",
    "const ",
    "var ",
    "function ",
    "async ",
    "def ",
    "class ",
    "import ",
    "from ",
    "export ",
    "return ",
    "if (",
    "for (",
    "while (",
    "struct ",
    "enum ",
    "impl ",
    "func ",
    "package ",
    "namespace ",
    "using ",
    "public ",
    "private ",
    "static ",
    "#include",
    "#!/",
    "@",
    "SELECT ",
    "INSERT ",
    "UPDATE ",
    "CREATE ",
    "<!DOCTYPE",
    "<?",
    "//",
    "/*",
];

/// What code is full of and sentences are not.
const MARKS: &[&str] = &[
    "=>", "->", "::", "==", "!=", "&&", "||", "</", "/>", "()", "{}", "[]", " = ", "+=", "\": ",
    "${", "<div",
];

/// Looks for a few signs. Two of them are enough.
fn is_code(text: &str) -> bool {
    let first = text.split_whitespace().next().unwrap_or_default();
    let sentence = text.ends_with(['.', '?', '!']) || text.contains(". ");
    if COMMANDS.contains(&first) && first.len() < text.len() && !sentence {
        return true;
    }
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let share = |count: usize| count as f32 / lines.len().max(1) as f32;
    let count = |test: &dyn Fn(&str) -> bool| lines.iter().filter(|line| test(line)).count();
    let begins = count(&|line| {
        let line = line.trim_start();
        BEGINNINGS.iter().any(|start| line.starts_with(start))
    });
    let ends = count(&|line| {
        line.trim_end()
            .ends_with([';', '{', '}', ')', ',', '>', ']'])
    });
    let indented = count(&|line| line.starts_with("  ") || line.starts_with('\t'));
    let marks = MARKS.iter().filter(|mark| text.contains(**mark)).count();
    let called = text
        .as_bytes()
        .windows(2)
        .any(|pair| (pair[0].is_ascii_alphanumeric() || pair[0] == b'_') && pair[1] == b'(');
    let signs = usize::from(begins > 0)
        + usize::from(ends > 0 && share(ends) >= 0.4)
        + usize::from(lines.len() > 1 && share(indented) >= 0.3)
        + usize::from(called)
        + marks.min(2);
    signs >= 2
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_are(kind: Kind, texts: &[&str]) {
        for text in texts {
            assert_eq!(Kind::of_text(text), kind, "{text:?}");
        }
    }

    #[test]
    fn sentences_are_words() {
        all_are(
            Kind::Words,
            &[
                "",
                "Meet at the pier at six, bring the lanterns",
                "Let me know when you are there (the pier, not the bar).",
                "Low Tide Club — Night Swim (2024)",
                "From here on it is all downhill",
                "see notes.md",
                "notes.md",
                "#123",
                "a/b testing",
                "He said: \"Wait!\" and left.",
                "Milk, eggs,\nbread and\nsome apples",
            ],
        );
    }

    #[test]
    fn links_are_recognised_with_and_without_a_scheme() {
        all_are(
            Kind::Link,
            &[
                "https://example.org/tide-tables/2026",
                "  http://localhost:8080 \n",
                "www.example.org",
                "example.org/a?b=c",
                "spotify://track/4uLU6hMCjMI75M1A2tKUQC",
            ],
        );
        all_are(
            Kind::Email,
            &["sam@example.org", "mailto:sam.b+news@mail.example.org"],
        );
        all_are(
            Kind::Words,
            &["://", "https://", "sam@", "@sam", "sam@home"],
        );
    }

    #[test]
    fn the_parts_of_a_link_are_its_host_and_the_rest() {
        for (link, host, rest) in [
            ("https://www.example.org/a/b?c", "example.org", "/a/b?c"),
            ("https://example.org/", "example.org", ""),
            ("example.org#top", "example.org", "#top"),
            ("spotify://track/1", "spotify://track", "/1"),
        ] {
            assert_eq!(link_parts(link), (host, rest), "{link}");
        }
    }

    #[test]
    fn colours_are_read_as_in_style_sheets() {
        for (text, color) in [
            ("#1e90ff", [30, 144, 255, 255]),
            ("#FFF", [255, 255, 255, 255]),
            ("#ff000080", [255, 0, 0, 128]),
            ("rgb(30, 144, 255)", [30, 144, 255, 255]),
            ("rgba(255, 0, 0, 0.5)", [255, 0, 0, 128]),
            ("rgb(100% 0% 0% / 50%)", [255, 0, 0, 128]),
            ("hsl(120, 100%, 50%)", [0, 255, 0, 255]),
            ("hsl(0deg 0% 100%)", [255, 255, 255, 255]),
        ] {
            assert_eq!(Kind::of_text(text), Kind::Color(color), "{text}");
        }
        for text in [
            "#12345",
            "#ggg",
            "rgb(300, 0, 0)",
            "rgb(1, 2)",
            "hsl(1, 2, 3)",
        ] {
            assert_eq!(color(text), None, "{text}");
        }
    }

    #[test]
    fn numbers_and_telephone_numbers_are_told_apart() {
        all_are(
            Kind::Phone,
            &[
                "+1 555 0100",
                "+49.30.123456",
                "(555) 010-0199",
                "555-010-0199",
            ],
        );
        all_are(
            Kind::Number,
            &[
                "42",
                "1,234.50",
                "-3.5",
                "$12",
                "99 %",
                "0xFF",
                "192.168.100.200",
                "555 0100",
            ],
        );
        all_are(
            Kind::Words,
            &["2026-12-24", "14:30", "3 apples", "v1.2.3", "-", "0x"],
        );
    }

    #[test]
    fn places_of_files_are_recognised() {
        all_are(
            Kind::Path,
            &[
                "/usr/local/bin",
                "~/Desktop/Night Swim.jpg",
                r"C:\Users\sam",
                r"\\server\share",
            ],
        );
        all_are(Kind::Words, &["/", "~", "and/or", "/ 2"]);
    }

    #[test]
    fn code_is_recognised_by_more_than_one_sign() {
        all_are(
            Kind::Code,
            &[
                "fn flare(radius: f32) -> Path",
                "let x = 3;",
                "const area = (w, h) => w * h;",
                "if (a == b) {\n  return c;\n}",
                "def area(w, h):\n    return w * h",
                "<div class=\"card\">Hello</div>",
                "{\n  \"name\": \"oriel\",\n  \"private\": true\n}",
                "SELECT name FROM songs WHERE plays > 3;",
                "git push origin main",
                "cargo build --release",
                "#include <stdio.h>\nint main() {}",
            ],
        );
    }

    #[test]
    fn a_long_text_is_judged_by_its_beginning() {
        let text = format!("Dear Sam, {}", "all is well. ".repeat(100_000));
        assert_eq!(Kind::of_text(&text), Kind::Words);
        let accents = "é".repeat(3 * ENOUGH);
        assert_eq!(Kind::of_text(&accents), Kind::Words);
    }

    #[test]
    fn every_kind_is_in_a_group() {
        for (text, group) in [
            ("hello", Group::Text),
            ("https://example.org", Group::Links),
            ("let x = 3;", Group::Code),
            ("#1e90ff", Group::Colors),
            ("/usr/bin", Group::Files),
        ] {
            assert_eq!(Kind::of_text(text).group(), group);
        }
    }
}
