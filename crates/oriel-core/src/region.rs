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
        Self {
            month_first: false,
            decimal: '.',
            group: ',',
        }
    }
}

/// A space where no line ends, and a narrow one.
const SPACE: char = '\u{a0}';
const NARROW_SPACE: char = '\u{202f}';

impl Region {
    /// The habits of a place, with the signs that the system has for its numbers. The
    /// second one can be empty.
    pub fn new(month_first: bool, decimal: &str, group: &str) -> Self {
        let usual = Self {
            month_first,
            ..Self::default()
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
