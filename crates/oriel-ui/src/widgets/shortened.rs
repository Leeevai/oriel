//! Names that are cut in the middle.

use crate::Ui;
use oriel_draw::TextStyle;

impl Ui<'_> {
    /// Takes characters out of the middle of a name until it fits into `width`.
    /// The names of files often differ at their ends only.
    pub fn shortened(&mut self, name: &str, style: &TextStyle, width: f32) -> String {
        let style = style.lines(1);
        let mut fits = |text: &str| self.canvas.measure(text, &style, f32::MAX).w <= width;
        if fits(name) {
            return name.to_owned();
        }
        let letters: Vec<char> = name.chars().collect();
        let with = |kept: usize| -> String {
            let mut end = kept / 2;
            // A dot right after the dots in the middle would look like one of them.
            if end + 1 < kept && letters[letters.len() - end..].first() == Some(&'.') {
                end += 1;
            }
            let start = &letters[..kept - end];
            let end = &letters[letters.len() - end..];
            start.iter().chain(['…'].iter()).chain(end).collect()
        };
        // Look for the most characters that still fit.
        let (mut least, mut most) = (1, letters.len().max(2) - 1);
        while least < most {
            let middle = (least + most).div_ceil(2);
            if fits(&with(middle)) {
                least = middle;
            } else {
                most = middle - 1;
            }
        }
        with(least)
    }

    /// The first of some `texts` that fits into `width`, or else the last.
    pub fn fitting<'a>(&mut self, texts: &[&'a str], style: &TextStyle, width: f32) -> &'a str {
        let style = style.lines(1);
        let mut fits = |text: &&&str| self.canvas.measure(text, &style, f32::MAX).w <= width;
        let found = texts.iter().find(&mut fits).or(texts.last());
        found.copied().unwrap_or_default()
    }

    /// Puts a name on two lines if one is too short for it, and shortens the second
    /// if that has to be. A line ends between two words where that is possible.
    pub fn in_two(&mut self, name: &str, style: &TextStyle, width: f32) -> [String; 2] {
        let style = style.lines(1);
        let mut fits = |text: &str| self.canvas.measure(text, &style, f32::MAX).w <= width;
        if fits(name) {
            return [name.to_owned(), String::new()];
        }
        let ends: Vec<usize> = name.char_indices().map(|(at, _)| at).skip(1).collect();
        let longest = ends.partition_point(|&end| fits(name[..end].trim_end()));
        let Some(&most) = ends.get(longest.max(1) - 1) else {
            return [self.shortened(name, &style, width), String::new()];
        };
        let joins = |end: usize| {
            let before = name[..end].ends_with([' ', '-', '_', ',']);
            before || name[end..].starts_with(['.', '('])
        };
        let half = most / 2;
        let good = ends[..longest.max(1)].iter().rev();
        let good = good.copied().find(|&end| end > half && joins(end));
        let (first, rest) = name.split_at(good.unwrap_or(most));
        let rest = self.shortened(rest.trim_start(), &style, width);
        [first.trim_end().to_owned(), rest]
    }
}

#[cfg(test)]
mod tests {
    use crate::bench::Bench;

    #[test]
    fn the_ends_of_a_long_name_stay() {
        let mut bench = Bench::new(100, 20);
        bench.paint(|ui| {
            let style = ui.look.text(11.0);
            assert_eq!(ui.shortened("a.txt", &style, 90.0), "a.txt");
            let long = "Minutes of the meeting in March (final).pdf";
            let short = ui.shortened(long, &style, 90.0);
            assert!(
                short.starts_with("Minu") && short.ends_with(".pdf"),
                "{short}"
            );
            let width = ui.canvas.measure(&short, &style, f32::MAX).w;
            assert!((70.0..=90.0).contains(&width), "{width}");
            assert_eq!(ui.shortened("ab", &style, 1.0), "a…");
            for width in 30..90 {
                let short = ui.shortened("Night Swim.jpg", &style, width as f32);
                assert!(!short.contains("…."), "{short}");
            }
        });
    }

    #[test]
    fn the_longest_words_that_fit_are_taken() {
        let mut bench = Bench::new(100, 20);
        bench.paint(|ui| {
            let style = ui.look.text(11.0);
            let texts = ["in 3 min, until 15:05", "in 3 min", "soon"];
            let mut taken = |width: f32| ui.fitting(&texts, &style, width);
            assert_eq!([200.0, 60.0, 1.0].map(&mut taken), texts);
            assert_eq!(ui.fitting(&[], &style, 200.0), "");
        });
    }

    #[test]
    fn a_name_on_two_lines_breaks_between_words() {
        let mut bench = Bench::new(100, 20);
        bench.paint(|ui| {
            let style = ui.look.text(11.0);
            for (first, gap, rest) in [
                ("a.txt", "", ""),
                ("Minutes of the", " ", "meeting.pdf"),
                ("tide-times-", "", "lighthouses.pdf"),
            ] {
                let name = format!("{first}{gap}{rest}");
                // As wide as the longer line.
                let mut wide = |text: &str| ui.canvas.measure(text, &style, f32::MAX).w;
                let width = wide(first).max(wide(rest)) + 2.0;
                assert_eq!(ui.in_two(&name, &style, width), [first, rest], "{name}");
            }
            let [first, rest] = ui.in_two(&"m".repeat(60), &style, 80.0);
            assert!(first.len() > 5 && rest.contains('…'), "{first} {rest}");
            for name in ["", "é", "éé"] {
                let lines = ui.in_two(name, &style, 1.0);
                assert!(
                    name.starts_with(&lines[0]) || lines[0].contains('…'),
                    "{lines:?}"
                );
            }
        });
    }
}
