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
}
