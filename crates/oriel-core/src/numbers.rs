//! Numbers as people type them.

use crate::region::Region;

/// Reads one word as a number: `1.5`, `1,5`, `10,000`, `10.000`, `1'000`, `1,234.5` and
/// `1.234,5` are all fine. The region decides what `1.234` is.
pub fn read(word: &str, region: Region) -> Option<f64> {
    let marks: Vec<(usize, char)> = word
        .char_indices()
        .filter(|(_, c)| !c.is_ascii_digit())
        .collect();
    let Some(&(at, last)) = marks.last() else {
        return word.parse().ok();
    };
    let (before, after) = (&word[..at], &word[at + last.len_utf8()..]);
    let same = marks.iter().filter(|(_, mark)| *mark == last).count();
    let is_decimal = match last {
        '.' | ',' if marks.len() == 1 => {
            let is_group = after.len() == 3 && before.len() <= 3;
            let is_group = is_group && !before.is_empty() && !before.starts_with('0');
            // A point can be on the keyboard where numbers have none.
            let is_decimal = last == region.decimal || last == '.' && region.group != '.';
            // Nobody writes zeros for nothing.
            !is_group || is_decimal && after != "000"
        }
        '.' | ',' => same == 1,
        _ => false,
    };
    let (whole, part) = if is_decimal {
        (before, after)
    } else {
        (word, "0")
    };
    let whole = if whole.is_empty() { "0" } else { whole };
    let mark = whole.chars().find(|c| !c.is_ascii_digit());
    let groups: Vec<&str> = match mark {
        Some(mark) if ".,'’".contains(mark) => whole.split(mark).collect(),
        Some(_) => return None,
        None => vec![whole],
    };
    let are_groups = |groups: &[&str]| {
        (1..=3).contains(&groups[0].len()) && groups[1..].iter().all(|group| group.len() == 3)
    };
    if groups.len() > 1 && !are_groups(&groups) {
        return None;
    }
    let digits = groups.concat();
    let plain = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_digit());
    let is_number = plain(&digits) && plain(part);
    is_number
        .then(|| format!("{digits}.{part}").parse().ok())
        .flatten()
}

/// Reads a number at the start of some words. It can go on in the next ones, as in `10 000`
/// or `1 234,5`. Returns how many belong to it.
pub fn read_words(words: &[impl AsRef<str>], region: Region) -> Option<(usize, f64)> {
    let first = words.first()?.as_ref();
    let number = read(first, region)?;
    let plain = |text: &str| text.chars().all(|c| c.is_ascii_digit());
    if !plain(first) || first.len() > 3 || first.starts_with('0') {
        return Some((1, number));
    }
    let (mut text, mut count) = (String::from(first), 1);
    for word in &words[1..] {
        let word = word.as_ref();
        let (group, part) = word.split_once(['.', ',']).unwrap_or((word, "0"));
        if group.len() != 3 || !plain(group) || !plain(part) || part.is_empty() {
            break;
        }
        text += group;
        count += 1;
        if group.len() < word.len() {
            text = format!("{text}.{part}");
            break;
        }
    }
    Some((count, text.parse().ok()?))
}

/// Reads a number below 100 that is written out, such as `five`, `twenty-five` or `forty
/// five`. Returns how many words belong to it.
pub fn spoken(words: &[impl AsRef<str>]) -> Option<(usize, f64)> {
    const ONES: [&str; 19] = [
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: [&str; 8] = [
        "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];
    let place = |list: &[&str], word: &str| list.iter().position(|name| *name == word);
    let one = |word: &str| place(&ONES, word).map(|at| at as f64 + 1.0);
    let ten = |word: &str| place(&TENS, word).map(|at| at as f64 * 10.0 + 20.0);
    let below_ten = |word: &str| one(word).filter(|number| *number < 10.0);
    let first = words.first()?.as_ref();
    if let Some((tens, ones)) = first.split_once('-') {
        return Some((1, ten(tens)? + below_ten(ones)?));
    }
    let Some(tens) = ten(first) else {
        return one(first).map(|number| (1, number));
    };
    let next = words.get(1).and_then(|word| below_ten(word.as_ref()));
    Some((1 + usize::from(next.is_some()), tens + next.unwrap_or(0.0)))
}

/// Reads a fraction in one word: `1/2`, `½` or `1½`.
pub fn fraction(word: &str) -> Option<f64> {
    if let Some((part, whole)) = word.split_once('/') {
        let digit = |text: &str| text.parse().ok().filter(|_| text.len() == 1);
        let (part, whole): (u8, u8) = (digit(part)?, digit(whole)?);
        return (0 < part && part < whole).then(|| f64::from(part) / f64::from(whole));
    }
    let last = word.chars().last()?;
    let part = match last {
        '½' => 1.0 / 2.0,
        '⅓' => 1.0 / 3.0,
        '⅔' => 2.0 / 3.0,
        '¼' => 1.0 / 4.0,
        '¾' => 3.0 / 4.0,
        _ => return None,
    };
    match &word[..word.len() - last.len_utf8()] {
        "" => Some(part),
        whole => Some(whole.parse::<u16>().ok().map(f64::from)? + part),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGLISH: Region = Region::USUAL;

    #[test]
    fn numbers_are_read_the_way_people_write_them() {
        for (word, number) in [
            ("0", 0.0),
            ("25", 25.0),
            ("1.5", 1.5),
            ("1,5", 1.5),
            (".5", 0.5),
            ("0.125", 0.125),
            ("0,125", 0.125),
            ("42.195", 42.195),
            ("42,195", 42_195.0),
            ("1234.567", 1234.567),
            ("10,000", 10_000.0),
            ("10.000", 10_000.0),
            ("1'000", 1000.0),
            ("1,234.5", 1234.5),
            ("1.234,5", 1234.5),
            ("1,234,567", 1_234_567.0),
            ("1,234,567.89", 1_234_567.89),
        ] {
            assert_eq!(read(word, ENGLISH), Some(number), "{word}");
        }
        for word in [
            "",
            ".",
            "5.",
            "1.2.3",
            "14.2.2027",
            "1,23,456",
            "1.234,567,8",
            "10,00,000",
            "-5",
            "+5",
            "5x",
            "1e3",
            "nan",
            "inf",
            "1:30",
            "1,234.567.8",
            "é",
            "½",
        ] {
            assert_eq!(read(word, ENGLISH), None, "{word}");
        }
    }

    #[test]
    fn three_digits_after_a_mark_depend_on_the_region() {
        let regions = [(".", ","), (",", "."), (",", " "), (".", "’")];
        let regions = regions.map(|(decimal, group)| Region::new(false, decimal, group));
        for (word, numbers) in [
            ("1.234", [1.234, 1234.0, 1.234, 1.234]),
            ("1,234", [1234.0, 1.234, 1.234, 1234.0]),
            ("10,000", [10_000.0; 4]),
            ("1.234,5", [1234.5; 4]),
            ("1’234", [1234.0; 4]),
        ] {
            assert_eq!(regions.map(|region| read(word, region)), numbers.map(Some));
            // The launcher reads them the same way.
            if word != "10,000" {
                let read = regions.map(|region| region.read(word).unwrap().0);
                assert_eq!(read, numbers);
            }
        }
    }

    #[test]
    fn a_number_can_go_on_in_the_next_words() {
        let first = |text: &str| read_words(&text.split(' ').collect::<Vec<_>>(), ENGLISH);
        assert_eq!(first("10 000 steps"), Some((2, 10_000.0)));
        assert_eq!(first("1 234 567"), Some((3, 1_234_567.0)));
        assert_eq!(first("1 234,5 kcal"), Some((2, 1234.5)));
        assert_eq!(first("10 00"), Some((1, 10.0)));
        assert_eq!(first("1000 000"), Some((1, 1000.0)));
        assert_eq!(first("2 45"), Some((1, 2.0)));
        assert_eq!(first("007 000"), Some((1, 7.0)));
        assert_eq!(first("ten 000"), None);
        assert_eq!(first(""), None);
    }

    #[test]
    fn small_numbers_can_be_written_out() {
        let first = |text: &str| spoken(&text.split(' ').collect::<Vec<_>>());
        assert_eq!(first("five min"), Some((1, 5.0)));
        assert_eq!(first("nineteen"), Some((1, 19.0)));
        assert_eq!(first("twenty minutes"), Some((1, 20.0)));
        assert_eq!(first("twenty five minutes"), Some((2, 25.0)));
        assert_eq!(first("forty-five"), Some((1, 45.0)));
        assert_eq!(first("twenty ten"), Some((1, 20.0)));
        for text in ["", "tea", "five-five", "twenty-ten", "half"] {
            assert_eq!(first(text), None, "{text}");
        }
    }

    #[test]
    fn fractions_are_one_word() {
        assert_eq!(fraction("1/2"), Some(0.5));
        assert_eq!(fraction("3/4"), Some(0.75));
        assert_eq!(fraction("½"), Some(0.5));
        assert_eq!(fraction("1½"), Some(1.5));
        for word in ["", "1", "4/3", "2/2", "0/2", "14/2", "1/2/3", "x½"] {
            assert_eq!(fraction(word), None, "{word}");
        }
    }
}
