//! How dates and numbers are written where somebody lives.

/// The habits of a place. The names of days and months are English everywhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    /// Whether the month comes before the day, as in `December 8`.
    pub month_first: bool,
    /// What comes after whole numbers: the point in `1,234.5`.
    pub decimal: char,
    /// What is between thousands: the comma in `1,234.5`.
    pub group: char,
}

impl Default for Region {
    fn default() -> Self {
        Self::USUAL
    }
}

/// A space where no line ends, and a narrow one.
const SPACE: char = '\u{a0}';
const NARROW_SPACE: char = '\u{202f}';
/// What some put between thousands, and nobody before the digits that are less than one.
const GAPS: [char; 5] = [' ', SPACE, NARROW_SPACE, '\'', '’'];

impl Region {
    /// What there is until the system has said anything: `8 December` and `1,234.5`.
    pub const USUAL: Self = Self {
        month_first: false,
        decimal: '.',
        group: ',',
    };

    /// The habits of a place, with the signs that the system has for its numbers. The
    /// second one can be empty.
    pub fn new(month_first: bool, decimal: &str, group: &str) -> Self {
        let usual = Self {
            month_first,
            ..Self::USUAL
        };
        // Some signs only go with other digits than the ones that are used here.
        let Some(decimal) = decimal.chars().next().filter(|sign| ".,".contains(*sign)) else {
            return usual;
        };
        let group = match group.chars().next() {
            Some(' ' | SPACE) => SPACE,
            Some(sign @ ('.' | ',' | '\'' | '’' | NARROW_SPACE)) if sign != decimal => sign,
            _ if decimal == usual.decimal => usual.group,
            // Nobody takes a space for the sign of the other places.
            _ => NARROW_SPACE,
        };
        Self {
            decimal,
            group,
            ..usual
        }
    }

    /// A day of a month: `8 December`, or `December 8`. The name may be a short one.
    pub fn day(self, day: i8, month: &str) -> String {
        if self.month_first {
            format!("{month} {day}")
        } else {
            format!("{day} {month}")
        }
    }

    /// The same with its year: `8 December 2026`, or `December 8, 2026`.
    pub fn date(self, day: i8, month: &str, year: i16) -> String {
        let comma = if self.month_first { "," } else { "" };
        format!("{}{comma} {year}", self.day(day, month))
    }

    /// Writes a number that has a point, such as `1234.5`, the way people do here.
    pub fn number(self, digits: &str) -> String {
        let start = usize::from(digits.starts_with('-'));
        let is_part = |sign: char| !sign.is_ascii_digit();
        let end = digits[start..].find(is_part);
        let end = end.map_or(digits.len(), |end| start + end);
        let mut text = digits[..start].to_owned();
        for (at, digit) in (start..end).zip(digits[start..end].chars()) {
            if at > start && (end - at).is_multiple_of(3) {
                text.push(self.group);
            }
            text.push(digit);
        }
        text + &self.plain(&digits[end..])
    }

    /// The same with nothing between thousands, which other programs understand better.
    pub fn plain(self, digits: &str) -> String {
        digits.replace('.', self.decimal.encode_utf8(&mut [0; 4]))
    }

    /// The same with nothing between thousands up to four digits, which can be read
    /// without help: `2000`, but `10,000`.
    pub fn short(self, digits: &str) -> String {
        let whole = digits.split('.').next().unwrap_or_default();
        if whole.len() < 5 {
            self.plain(digits)
        } else {
            self.number(digits)
        }
    }

    /// Reads the number that a text begins with, and says how long it is. It can be written
    /// as in any region: `1,234.5`, `1.234,5` and `1 234,5` are the same. What can mean two
    /// things, such as `1,234`, means what it does here.
    pub fn read(self, text: &str) -> Option<(f64, usize)> {
        let (mut digits, mut end, mut has_gaps) = (String::new(), 0, false);
        while let Some(sign) = text[end..].chars().next() {
            let after = &text[end + sign.len_utf8()..];
            if sign.is_ascii_digit() || matches!(sign, '.' | ',') {
                digits.push(sign);
            } else if GAPS.contains(&sign) && is_whole(&digits) && begins_with_thousands(after) {
                if !has_gaps && digits.len() > 3 {
                    break;
                }
                has_gaps = true;
            } else if sign != '_' || digits.is_empty() {
                break;
            }
            end += sign.len_utf8();
        }
        let marks = |mark| digits.matches(mark).count();
        let (points, commas) = (marks('.'), marks(','));
        let mark = if points > 0 { '.' } else { ',' };
        // Whether every mark is between thousands. Where commas are not for the digits that
        // are less than one, they always are.
        let mut parts = digits.split(mark);
        let first = parts.next().unwrap_or_default();
        let is_grouped = (1..=3).contains(&first.len())
            && !first.starts_with('0')
            && parts.all(|part| part.len() == 3)
            && (points + commas > 1 || mark == self.group || mark == ',' && self.decimal != ',');
        let plain = match (points, commas) {
            // The last mark comes before the digits that are less than one.
            (1.., 1..) if digits.rfind(',') > digits.rfind('.') => {
                digits.replace('.', "").replace(',', ".")
            }
            (1.., 1..) => digits.replace(',', ""),
            _ if is_grouped => digits.replace(mark, ""),
            _ => digits.replace(',', "."),
        };
        Some((plain.parse().ok()?, end))
    }
}

/// Whether there are digits, and nothing else.
fn is_whole(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|sign| sign.is_ascii_digit())
}

/// Whether a text begins with three digits, and not with more of them.
fn begins_with_thousands(text: &str) -> bool {
    text.chars().take_while(char::is_ascii_digit).count() == 3
}

/// Whether the month comes before the day in a pattern for dates, such as `MMMM d, y`.
/// macOS and Windows have such patterns. There is no answer if one of the two is missing.
pub fn has_month_first(pattern: &str) -> Option<bool> {
    // What is in quotes is text.
    let letters: Vec<char> = pattern
        .split('\'')
        .step_by(2)
        .flat_map(str::chars)
        .collect();
    let place = |is_it: fn(char, usize) -> bool| {
        let mut parts = letters.chunk_by(|a, b| a == b);
        parts.position(|part| is_it(part[0], part.len()))
    };
    let month = place(|letter, _| matches!(letter, 'M' | 'L'))?;
    // On Windows, three of them are the day of the week.
    let day = place(|letter, count| letter == 'd' && count < 3)?;
    Some(month < day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_written_in_the_order_of_the_region() {
        let british = Region::default();
        assert_eq!(british.day(8, "December"), "8 December");
        assert_eq!(british.date(8, "Dec", 2026), "8 Dec 2026");
        let american = Region::new(true, ".", ",");
        assert_eq!(american.day(8, "Dec"), "Dec 8");
        assert_eq!(american.date(8, "December", 2026), "December 8, 2026");
    }

    #[test]
    fn patterns_say_what_comes_first() {
        for pattern in [
            "MMMM d, y",
            "M/d/yy",
            "y-MM-dd",
            "y年M月d日",
            "y 'm'. MMMM d 'd'.",
            "dddd, MMMM d, yyyy",
        ] {
            assert_eq!(has_month_first(pattern), Some(true), "{pattern}");
        }
        for pattern in [
            "d. MMMM y",
            "d 'de' MMMM 'de' y",
            "d\u{200f}/M\u{200f}/y",
            "dddd d MMMM yyyy",
            "'den 'd MMMM yyyy",
        ] {
            assert_eq!(has_month_first(pattern), Some(false), "{pattern}");
        }
        for pattern in ["", "yyyy", "dddd", "MMMM yyyy"] {
            assert_eq!(has_month_first(pattern), None, "{pattern}");
        }
    }

    const ENGLISH: Region = Region::USUAL;
    const GERMAN: Region = Region {
        decimal: ',',
        group: '.',
        ..ENGLISH
    };
    const FRENCH: Region = Region {
        decimal: ',',
        group: NARROW_SPACE,
        ..ENGLISH
    };

    #[test]
    fn numbers_have_the_signs_of_the_region() {
        for (digits, english, german) in [
            ("0", "0", "0"),
            ("999.25", "999.25", "999,25"),
            ("1234567.891", "1,234,567.891", "1.234.567,891"),
            ("-1000", "-1,000", "-1.000"),
            ("-100", "-100", "-100"),
            ("2.5e20", "2.5e20", "2,5e20"),
        ] {
            assert_eq!(ENGLISH.number(digits), english);
            assert_eq!(GERMAN.number(digits), german);
        }
        assert_eq!(FRENCH.number("20000"), "20\u{202f}000");
        assert_eq!(GERMAN.plain("-1234567.891"), "-1234567,891");
    }

    #[test]
    fn numbers_can_be_typed_as_anywhere() {
        for region in [ENGLISH, GERMAN, FRENCH] {
            for (text, number) in [
                ("42", 42.0),
                (".5", 0.5),
                ("0,5", 0.5),
                ("0.125", 0.125),
                ("0,125", 0.125),
                ("1234.567", 1234.567),
                ("1234,5", 1234.5),
                ("1,234.5", 1234.5),
                ("1.234,5", 1234.5),
                ("1,234,567", 1_234_567.0),
                ("1.234.567", 1_234_567.0),
                ("1 234 567,8", 1_234_567.8),
                ("1\u{202f}234.567", 1234.567),
                ("1’234’567.8", 1_234_567.8),
                ("1_000", 1000.0),
            ] {
                assert_eq!(region.read(text), Some((number, text.len())), "{text}");
            }
            for text in ["", ".", "x", "1,2,3", "1.2.3", "1,234.567,8", "_1", " 100"] {
                assert_eq!(region.read(text), None, "{text}");
            }
        }
    }

    #[test]
    fn what_can_mean_two_things_means_what_it_does_here() {
        let read = |text| [ENGLISH, GERMAN, FRENCH].map(|region| region.read(text).unwrap().0);
        assert_eq!(read("1,234"), [1234.0, 1.234, 1.234]);
        // There is no point in French numbers, but there is one on many keyboards.
        assert_eq!(read("1.234"), [1.234, 1234.0, 1.234]);
    }

    #[test]
    fn a_number_ends_where_another_begins() {
        for (text, number, length) in [
            ("12 km", 12.0, 2),
            ("3 4", 3.0, 1),
            ("1 2345", 1.0, 1),
            ("1000 000", 1000.0, 4),
            ("1 000 00", 1000.0, 5),
            ("5'11", 5.0, 1),
            ("1 000 000 / 3", 1_000_000.0, 9),
        ] {
            assert_eq!(ENGLISH.read(text), Some((number, length)), "{text}");
        }
    }

    #[test]
    fn numbers_get_signs_that_go_with_their_digits() {
        let signs = |decimal, group| {
            let region = Region::new(false, decimal, group);
            (region.decimal, region.group)
        };
        assert_eq!(signs(",", "."), (',', '.'));
        assert_eq!(signs(".", "’"), ('.', '’'));
        assert_eq!(signs(",", " "), (',', SPACE));
        assert_eq!(signs(",", "\u{202f}"), (',', NARROW_SPACE));
        assert_eq!(signs(".", ""), ('.', ','));
        assert_eq!(signs(",", ""), (',', NARROW_SPACE));
        assert_eq!(signs(",", ","), (',', NARROW_SPACE));
        assert_eq!(signs("٫", "٬"), ('.', ','));
        assert_eq!(signs("", ""), ('.', ','));
    }
}
