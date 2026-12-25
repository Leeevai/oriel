//! Finding names by some of their letters.

/// Points for a letter at the beginning of the name, and at that of a word in it.
const START: i32 = 12;
const WORD: i32 = 9;
/// Points for a letter right after the one before.
const RUN: i32 = 8;
/// How much is lost where the letters begin in the middle of a word, as those of `word` in
/// 1Password do, and where they go on there after a gap.
const INSIDE: i32 = 8;
const GAP: i32 = 4;

/// How well `name` fits to the letters of `query`, which have to be in it in the same
/// order. The better name has the higher score. Spaces, capital letters and accents make
/// no difference: `vsc` finds Visual Studio Code.
pub fn score(query: &str, name: &str) -> Option<i32> {
    let wanted = query.chars().filter(|letter| !letter.is_whitespace());
    let wanted: Vec<char> = wanted.map(plain).collect();
    let letters: Vec<char> = name.chars().collect();
    if wanted.is_empty() || wanted.len() > letters.len() {
        return None;
    }
    let bonus = |at: usize| match at.checked_sub(1).map(|before| letters[before]) {
        None => START,
        Some(before) if !before.is_alphanumeric() => WORD,
        Some(before) if before.is_lowercase() && letters[at].is_uppercase() => WORD,
        // In Chinese and Japanese, nobody can see where a word begins.
        _ if letters[at].is_alphabetic() && !is_cased(letters[at]) => WORD,
        Some(_) => 0,
    };

    // The best score so far with the last wanted letter at each letter of the name.
    let mut last = vec![None::<i32>; letters.len()];
    for (index, wanted) in wanted.iter().enumerate() {
        let mut best = vec![None; letters.len()];
        // The best one with other letters in between. Each of those makes it worse.
        let mut apart = None;
        for at in 0..letters.len() {
            if at > 1 {
                apart = last[at - 2].max(apart).map(|score| score - 1);
            }
            if plain(letters[at]) != *wanted {
                continue;
            }
            let is_inside = bonus(at) == 0;
            let before = if index == 0 {
                let less = if is_inside { INSIDE } else { 0 };
                Some(-(at.min(6) as i32) - less)
            } else {
                let next_to = at.checked_sub(1).and_then(|before| last[before]);
                let less = if is_inside { GAP } else { 0 };
                let apart = apart.map(|score| score - less);
                next_to.map(|score| score + RUN).max(apart)
            };
            best[at] = before.map(|score| score + 1 + bonus(at));
        }
        last = best;
    }
    let best = last.into_iter().flatten().max()?;
    // Among names that fit equally well, the shorter one was meant.
    let rest = (letters.len() - wanted.len()).min(40) as i32;
    // A few letters from anywhere in a name are only there by chance.
    Some(best * 4 - rest).filter(|score| *score > 0)
}

/// Whether there are small and capital letters like this.
fn is_cased(letter: char) -> bool {
    letter.is_lowercase() || letter.is_uppercase()
}

/// A letter without its accent, and small.
fn plain(letter: char) -> char {
    match letter.to_lowercase().next().unwrap_or(letter) {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'è'..='ë' | 'ē' | 'ė' | 'ę' | 'ě' => 'e',
        'ğ' => 'g',
        'ì'..='ï' | 'ī' | 'ı' => 'i',
        'ł' => 'l',
        'ñ' | 'ń' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ő' => 'o',
        'ř' => 'r',
        'ś' | 'ş' | 'š' | 'ß' => 's',
        'ť' | 'ţ' => 't',
        'ù'..='ü' | 'ū' | 'ů' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        letter => letter,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names that fit, the best one first.
    fn sorted<'a>(query: &str, names: &[&'a str]) -> Vec<&'a str> {
        let mut found: Vec<_> = names
            .iter()
            .filter_map(|name| Some((score(query, name)?, *name)))
            .collect();
        found.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        found.into_iter().map(|(_, name)| name).collect()
    }

    #[test]
    fn letters_have_to_be_there_in_order() {
        for query in ["xyz", "redn", "", "finder and more"] {
            assert_eq!(score(query, "Finder"), None, "{query}");
        }
        assert!(score("fdr", "Finder").is_some());
    }

    #[test]
    fn beginnings_of_words_come_first() {
        let names = ["Visual Studio Code", "Advisor Cat", "VSCodium"];
        assert_eq!(sorted("vsc", &names)[0], "VSCodium");
        assert_eq!(sorted("vsc", &names[..2])[0], "Visual Studio Code");
        let names = ["Photo Booth", "Photos", "Shop Photo"];
        assert_eq!(
            sorted("photo", &names),
            ["Photos", "Photo Booth", "Shop Photo"]
        );
    }

    #[test]
    fn letters_inside_of_words_count_for_less() {
        for (query, name) in [("ip", "Clipboard"), ("te", "Notes"), ("vsc", "Advisor Cat")] {
            assert_eq!(score(query, name), None, "{query}");
        }
        for (query, name) in [
            ("code", "Xcode"),
            ("shop", "Adobe Photoshop 2026"),
            ("wrd", "Microsoft Word"),
            ("tlgrm", "Telegram"),
        ] {
            assert!(score(query, name).is_some(), "{query}");
        }
        let names = ["1Password", "Microsoft Word"];
        assert_eq!(sorted("word", &names)[0], "Microsoft Word");
        assert!(score("word", names[1]) > score("word", names[0]).map(|less| less * 2));
    }

    /// Everything that is left keeps its order while somebody goes on typing.
    #[test]
    fn another_letter_does_not_shuffle_the_names() {
        let names = [
            "Calendar",
            "Calculator",
            "Photos",
            "Photo Booth",
            "Adobe Photoshop 2026",
            "Terminal",
            "Telegram",
            "TextEdit",
            "Visual Studio Code",
            "Android Studio",
            "Xcode",
        ];
        for text in ["photos", "calculator", "terminal", "studio", "code", "vsc"] {
            let mut before = sorted(&text[..2], &names);
            for end in 3..=text.len() {
                let now = sorted(&text[..end], &names);
                before.retain(|name| now.contains(name));
                assert_eq!(now, before, "{}", &text[..end]);
                before = now;
            }
        }
    }

    #[test]
    fn letters_together_are_better_than_apart() {
        let names = ["System Audio Finder", "Safari"];
        assert_eq!(sorted("saf", &names)[0], "Safari");
        assert!(score("code", "Xcode") > score("code", "Cooled Tile"));
    }

    #[test]
    fn capitals_accents_and_spaces_do_not_matter() {
        for (query, name) in [
            ("CAFE", "Café"),
            ("é", "e"),
            ("git hub", "GitHub Desktop"),
            ("bär", "Ein Bär"),
            ("本", "日本語"),
            ("e", "🎉e"),
        ] {
            assert!(score(query, name).is_some(), "{query}");
        }
        // A capital inside of a word begins another.
        let names = ["Forthwith Hum", "TextHub"];
        assert_eq!(sorted("th", &names)[0], "TextHub");
    }
}
