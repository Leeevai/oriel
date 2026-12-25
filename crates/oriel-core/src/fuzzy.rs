//! Finding names by some of their letters.

/// Points for a letter at the beginning of the name, and at that of a word in it.
const START: i32 = 12;
const WORD: i32 = 9;
/// Points for a letter right after the one before.
const RUN: i32 = 8;

/// How well a name fits, and which of its letters were meant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    /// The better one is higher.
    pub score: i32,
    /// Where the letters begin in the name, in bytes.
    pub at: Vec<usize>,
}

/// Looks for the letters of `query` in `name`, in the same order. Spaces, capital
/// letters and accents make no difference: `vsc` finds Visual Studio Code.
pub fn find(query: &str, name: &str) -> Option<Match> {
    let wanted: Vec<char> = query.chars().filter(|c| !c.is_whitespace()).collect();
    let wanted: Vec<char> = wanted.into_iter().map(plain).collect();
    let letters: Vec<(usize, char)> = name.char_indices().collect();
    if wanted.is_empty() || wanted.len() > letters.len() {
        return None;
    }
    let bonus: Vec<i32> = (0..letters.len())
        .map(|index| match index.checked_sub(1).map(|at| letters[at].1) {
            None => START,
            Some(before) if !before.is_alphanumeric() => WORD,
            Some(before) if before.is_lowercase() && letters[index].1.is_uppercase() => WORD,
            Some(_) => 0,
        })
        .collect();

    // `best[i][j]` is the best score with letter i of the query at letter j of the
    // name, and `from[i][j]` where the letter before was then.
    let mut best = vec![vec![None::<i32>; letters.len()]; wanted.len()];
    let mut from = vec![vec![0; letters.len()]; wanted.len()];
    for (i, wanted) in wanted.iter().enumerate() {
        // The best place for the letter before, if there are others in between.
        // Each of those makes it worse.
        let mut apart: Option<(i32, usize)> = None;
        for j in 0..letters.len() {
            if i > 0 && j > 1 {
                apart = apart.map(|(score, at)| (score - 1, at));
                if let Some(score) = best[i - 1][j - 2]
                    && apart.is_none_or(|(other, _)| score > other)
                {
                    apart = Some((score - 1, j - 2));
                }
            }
            if plain(letters[j].1) != *wanted {
                continue;
            }
            let before = if i == 0 {
                Some((-(j.min(6) as i32), 0))
            } else {
                let next_to = j.checked_sub(1);
                let next_to = next_to.and_then(|at| Some((best[i - 1][at]? + RUN, at)));
                next_to.into_iter().chain(apart).max()
            };
            let Some((score, at)) = before else {
                continue;
            };
            best[i][j] = Some(score + 1 + bonus[j]);
            from[i][j] = at;
        }
    }

    let last = best.last()?.iter().enumerate();
    let last = last.filter_map(|(at, score)| score.map(|score| (score, std::cmp::Reverse(at))));
    let (score, std::cmp::Reverse(mut at)) = last.max()?;
    let mut places = vec![0; wanted.len()];
    for i in (0..wanted.len()).rev() {
        places[i] = letters[at].0;
        at = from[i][at];
    }
    // Among names that fit equally well, the shorter one was meant.
    let rest = (letters.len() - wanted.len()).min(40) as i32;
    Some(Match {
        score: score * 4 - rest,
        at: places,
    })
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
            .filter_map(|name| Some((find(query, name)?.score, *name)))
            .collect();
        found.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        found.into_iter().map(|(_, name)| name).collect()
    }

    #[test]
    fn letters_have_to_be_there_in_order() {
        assert_eq!(find("xyz", "Finder"), None);
        assert_eq!(find("redn", "Finder"), None);
        assert_eq!(find("", "Finder"), None);
        assert_eq!(find("finder and more", "Finder"), None);
        assert_eq!(find("fdr", "Finder").unwrap().at, [0, 3, 5]);
    }

    #[test]
    fn beginnings_of_words_come_first() {
        let names = ["Visual Studio Code", "Advisor Cat", "VSCodium"];
        assert_eq!(sorted("vsc", &names)[0], "VSCodium");
        assert_eq!(sorted("vsc", &names[..2])[0], "Visual Studio Code");
        assert_eq!(find("vsc", names[0]).unwrap().at, [0, 7, 14]);
        let names = ["Photo Booth", "Photos", "Shop Photo"];
        assert_eq!(
            sorted("photo", &names),
            ["Photos", "Photo Booth", "Shop Photo"]
        );
        assert_eq!(sorted("te", &["Notes", "Terminal"]), ["Terminal", "Notes"]);
    }

    #[test]
    fn letters_together_are_better_than_apart() {
        let names = ["System Audio Finder", "Safari"];
        assert_eq!(sorted("saf", &names)[0], "Safari");
        assert_eq!(find("code", "Xcode").unwrap().at, [1, 2, 3, 4]);
    }

    #[test]
    fn capitals_accents_and_spaces_do_not_matter() {
        assert!(find("CAFE", "Café").is_some());
        assert!(find("é", "e").is_some());
        assert!(find("git hub", "GitHub Desktop").is_some());
        assert_eq!(find("ü", "Aü").unwrap().at, [1]);
        // A capital inside of a word begins another.
        let names = ["Forthwith Hum", "TextHub"];
        assert_eq!(sorted("th", &names)[0], "TextHub");
    }

    #[test]
    fn places_are_where_letters_begin() {
        for (query, name) in [("bär", "Ein Bär"), ("本", "日本語"), ("e", "🎉e")] {
            for at in find(query, name).unwrap().at {
                assert!(name.is_char_boundary(at), "{name}");
            }
        }
    }
}
