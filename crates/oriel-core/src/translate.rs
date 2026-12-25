//! Languages, and turning text from one into another.

use serde_json::{Value, json};

macro_rules! languages {
    ($($code:literal $name:literal,)+) => {
        /// Every language that can be chosen: its code, and its name for people.
        pub const LANGUAGES: &[(&str, &str)] = &[$(($code, $name)),+];
        /// The same, after the language of the person.
        pub const OR_OWN: &[(&str, &str)] = &[(AUTO, "Your language"), $(($code, $name)),+];
        /// The same, after one that depends on the language of the person.
        pub const OR_OTHER: &[(&str, &str)] = &[(AUTO, "Automatic"), $(($code, $name)),+];
    };
}

/// What is stored instead of a language that follows from others.
pub const AUTO: &str = "auto";

languages! {
    "ar" "Arabic",
    "az" "Azerbaijani",
    "eu" "Basque",
    "bn" "Bengali",
    "bg" "Bulgarian",
    "ca" "Catalan",
    "zh" "Chinese, simplified",
    "zh-TW" "Chinese, traditional",
    "cs" "Czech",
    "da" "Danish",
    "nl" "Dutch",
    "en" "English",
    "eo" "Esperanto",
    "et" "Estonian",
    "fi" "Finnish",
    "fr" "French",
    "gl" "Galician",
    "de" "German",
    "el" "Greek",
    "he" "Hebrew",
    "hi" "Hindi",
    "hu" "Hungarian",
    "id" "Indonesian",
    "ga" "Irish",
    "it" "Italian",
    "ja" "Japanese",
    "ko" "Korean",
    "lv" "Latvian",
    "lt" "Lithuanian",
    "ms" "Malay",
    "nb" "Norwegian",
    "fa" "Persian",
    "pl" "Polish",
    "pt" "Portuguese",
    "ro" "Romanian",
    "ru" "Russian",
    "sk" "Slovak",
    "sl" "Slovenian",
    "es" "Spanish",
    "sv" "Swedish",
    "tl" "Tagalog",
    "th" "Thai",
    "tr" "Turkish",
    "uk" "Ukrainian",
    "ur" "Urdu",
    "vi" "Vietnamese",
}

/// Finds the language that a code such as `de-AT` or `zh_Hant_HK` is about.
pub fn known(code: &str) -> Option<&'static str> {
    let code = code.to_lowercase().replace('_', "-");
    let mut parts = code.split('-');
    let main = match parts.next()? {
        "no" | "nn" => "nb",
        "iw" => "he",
        "in" => "id",
        "fil" => "tl",
        // Servers have their own code for it.
        "zt" => return Some("zh-TW"),
        "pb" => "pt",
        "zh" if parts.any(|part| ["hant", "tw", "hk", "mo"].contains(&part)) => "zh-TW",
        main => main,
    };
    let mut languages = LANGUAGES.iter();
    languages
        .find(|(code, _)| *code == main)
        .map(|(code, _)| *code)
}

/// The name of a language for people. One that is not known keeps its code.
pub fn name(code: &str) -> &str {
    let same = known(code).and_then(|code| LANGUAGES.iter().find(|(known, _)| *known == code));
    same.map_or(code, |(_, name)| name)
}

/// The language to translate into, and the one for text that is in it already.
/// `to` and `second` are what the settings say, and `own` the languages of the
/// person, the most important one first.
pub fn targets<'a>(to: &'a str, second: &'a str, own: &[&'a str]) -> (&'a str, &'a str) {
    let to = if to == AUTO {
        own.first().copied().unwrap_or("en")
    } else {
        to
    };
    let chosen = Some(second).filter(|second| *second != AUTO);
    let others = chosen.into_iter().chain(own.iter().copied());
    // Whoever reads just one language may still write to people in another.
    let mut others = others.chain(["en", "es"]);
    let second = others.find(|language| *language != to);
    (to, second.unwrap_or(to))
}

/// What to translate, and into what.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Question {
    pub text: String,
    /// The language of the text, if somebody said it.
    pub from: Option<String>,
    pub to: String,
    /// What it is translated into if it is in that language already.
    pub second: String,
}

impl Question {
    /// Whether this only goes on from another question, as it does while somebody
    /// types, so that there may be more to come.
    pub fn goes_on(&self, before: Option<&Self>) -> bool {
        let same = before.is_none_or(|before| {
            (&self.from, &self.to, &self.second) == (&before.from, &before.to, &before.second)
        });
        let length = before.map_or(0, |before| before.text.chars().count());
        same && self.text.chars().count().abs_diff(length) <= 2
    }
}

/// Text in another language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translated {
    pub text: String,
    pub from: String,
    pub to: String,
}

/// Why there is no translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// Nothing here can translate.
    Nobody,
    /// The system is too old for it.
    TooOld,
    /// Nobody knows which language it is.
    Unknown,
    /// The system could translate between these, but does not have them yet.
    Missing { from: String, to: String },
    /// There is no way from one to the other.
    Unsupported { from: String, to: String },
    /// Something else, in words for people.
    Other(String),
}

/// What became of a question.
pub type Answer = Result<Translated, Problem>;

/// The longest text that is translated, in characters.
pub const LONGEST: usize = 10_000;

/// The last question and the last answer. While somebody types, the answer is
/// about what was there a moment ago.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Translation {
    /// The languages there are, if that is known.
    pub languages: Vec<&'static str>,
    /// Whether nothing here can translate.
    pub nobody: bool,
    pub asked: Option<Question>,
    /// The question that the answer belongs to.
    pub answered: Option<(Question, Answer)>,
}

impl Translation {
    /// Whether an answer to the last question is still to come.
    pub fn is_waiting(&self) -> bool {
        let answered = self.answered.as_ref().map(|(question, _)| question);
        self.asked.is_some() && self.asked.as_ref() != answered
    }

    /// Takes in an answer, unless something else was asked since.
    pub fn hear(&mut self, question: Question, answer: Answer) {
        if self.asked.as_ref() == Some(&question) {
            self.answered = Some((question, answer));
        }
    }

    /// Forgets what was asked, since there is nothing to translate any more.
    pub fn clear(&mut self) {
        (self.asked, self.answered) = (None, None);
    }
}

/// The question that asks the program on macOS for its languages.
pub const LANGUAGES_PLEASE: &str = "{}";

/// Reads languages from what the program or a server answers, without those that
/// nobody could choose.
pub fn read_languages(answer: &str) -> Vec<&'static str> {
    let answer: Value = serde_json::from_str(answer).unwrap_or_default();
    let list = answer["languages"].as_array().or(answer.as_array());
    let codes = list.into_iter().flatten().filter_map(|language| {
        let code = language.as_str().or(language["code"].as_str())?;
        known(code)
    });
    let mut codes: Vec<_> = codes.collect();
    codes.sort_unstable();
    codes.dedup();
    codes
}

/// Writes a question for the program that translates on macOS.
pub fn write(question: &Question) -> String {
    let mut line = json!({
        "text": question.text,
        "to": question.to,
        "second": question.second,
    });
    if let Some(from) = &question.from {
        line["from"] = json!(from);
    }
    line.to_string()
}

/// Reads what that program answers.
pub fn read(line: &str) -> Option<Answer> {
    let answer: Value = serde_json::from_str(line).ok()?;
    let text = |name: &str| answer[name].as_str().unwrap_or_default().to_owned();
    let (from, to) = (text("from"), text("to"));
    if let Some(problem) = answer["problem"].as_str() {
        return Some(Err(match problem {
            "old" => Problem::TooOld,
            "unknown" => Problem::Unknown,
            "missing" => Problem::Missing { from, to },
            "unsupported" => Problem::Unsupported { from, to },
            _ => Problem::Other("It could not be translated".into()),
        }));
    }
    let text = answer["text"].as_str()?.to_owned();
    Some(Ok(Translated { text, from, to }))
}

/// Writes a question for a server that speaks the language of LibreTranslate.
/// `to` is what it is translated into.
pub fn write_request(question: &Question, to: &str, key: &str) -> String {
    let code = |code: &str| match code {
        "zh-TW" => "zt".to_owned(),
        code => code.to_owned(),
    };
    let mut request = json!({
        "q": question.text,
        "source": question.from.as_deref().map_or(AUTO.into(), code),
        "target": code(to),
        "format": "text",
    });
    if !key.is_empty() {
        request["api_key"] = json!(key);
    }
    request.to_string()
}

/// Reads what such a server answers.
pub fn read_reply(reply: &str, question: &Question, to: &str) -> Answer {
    let reply: Value = serde_json::from_str(reply)
        .map_err(|_| Problem::Other("The server does not translate".into()))?;
    if let Some(error) = reply["error"].as_str() {
        return Err(Problem::Other(error.to_owned()));
    }
    let detected = reply["detectedLanguage"]["language"].as_str();
    let from = question.from.as_deref().or(detected).unwrap_or(AUTO);
    let text = reply["translatedText"]
        .as_str()
        .ok_or(Problem::Other("The server does not translate".into()))?;
    Ok(Translated {
        text: text.to_owned(),
        from: from.to_owned(),
        to: to.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(text: &str) -> Question {
        Question {
            text: text.into(),
            from: None,
            to: "en".into(),
            second: "es".into(),
        }
    }

    #[test]
    fn codes_have_regions_and_scripts() {
        assert_eq!(known("de-AT"), Some("de"));
        assert_eq!(known("en_US"), Some("en"));
        assert_eq!(known("zh-Hans"), Some("zh"));
        assert_eq!(known("zh-Hant-HK"), Some("zh-TW"));
        assert_eq!(known("zh-TW"), Some("zh-TW"));
        assert_eq!(known("no"), Some("nb"));
        assert_eq!(known("tlh"), None);
        assert_eq!((name("pt-BR"), name("tlh")), ("Portuguese", "tlh"));
    }

    #[test]
    fn every_language_is_there_once() {
        for (index, (code, name)) in LANGUAGES.iter().enumerate() {
            assert_eq!(known(code), Some(*code));
            let earlier = &LANGUAGES[..index];
            assert!(!earlier.iter().any(|(c, n)| c == code || n == name));
            assert!(index == 0 || LANGUAGES[index - 1].1 < *name, "{name}");
        }
    }

    #[test]
    fn languages_follow_from_those_of_the_person() {
        assert_eq!(targets(AUTO, AUTO, &["de", "fr"]), ("de", "fr"));
        assert_eq!(targets(AUTO, AUTO, &["de"]), ("de", "en"));
        assert_eq!(targets(AUTO, AUTO, &["en"]), ("en", "es"));
        assert_eq!(targets("fr", AUTO, &["de", "fr"]), ("fr", "de"));
        assert_eq!(targets("fr", "ja", &["de"]), ("fr", "ja"));
        assert_eq!(
            targets("fr", "fr", &[]),
            ("fr", "en"),
            "it has to be another one"
        );
    }

    #[test]
    fn questions_are_one_line() {
        let mut two = question("Guten\nMorgen \"du\"");
        assert!(!write(&two).contains('\n') && !write(&two).contains("from"));
        two.from = Some("de".into());
        let line: Value = serde_json::from_str(&write(&two)).unwrap();
        assert_eq!(
            (&line["from"], &line["text"]),
            (&json!("de"), &json!(two.text))
        );
    }

    #[test]
    fn typing_goes_on_from_the_last_question() {
        assert!(question("G").goes_on(None));
        assert!(question("Gut").goes_on(Some(&question("Gu"))));
        assert!(question("G").goes_on(Some(&question("Gu"))));
        assert!(!question("Guten Morgen").goes_on(None), "it was pasted");
        let mut other = question("Gut");
        other.to = "fr".into();
        assert!(
            !other.goes_on(Some(&question("Gut"))),
            "nobody types a language"
        );
    }

    #[test]
    fn answers_are_read() {
        let answer = read(r#"{"text":"Good morning","from":"de","to":"en"}"#);
        let expected = Translated {
            text: "Good morning".into(),
            from: "de".into(),
            to: "en".into(),
        };
        assert_eq!(answer, Some(Ok(expected)));
        let missing = read(r#"{"problem":"missing","from":"de","to":"ja"}"#);
        let (from, to) = ("de".into(), "ja".into());
        assert_eq!(missing, Some(Err(Problem::Missing { from, to })));
        assert_eq!(
            read(r#"{"problem":"unknown"}"#),
            Some(Err(Problem::Unknown))
        );
        assert!(read("{}").is_none() && read("Killed").is_none());
    }

    #[test]
    fn servers_are_asked_and_heard() {
        let asked = question("Guten Morgen");
        let request: Value = serde_json::from_str(&write_request(&asked, "zh-TW", "")).unwrap();
        assert_eq!(
            (&request["source"], &request["target"]),
            (&json!("auto"), &json!("zt"))
        );
        assert!(request.get("api_key").is_none());
        assert!(write_request(&asked, "en", "abc").contains("\"api_key\":\"abc\""));
        let reply = r#"{"detectedLanguage":{"confidence":90,"language":"de"},"translatedText":"Good morning"}"#;
        let answer = read_reply(reply, &asked, "en").unwrap();
        assert_eq!(
            (answer.text.as_str(), answer.from.as_str()),
            ("Good morning", "de")
        );
        let error = read_reply(r#"{"error":"Invalid API key"}"#, &asked, "en");
        assert_eq!(error, Err(Problem::Other("Invalid API key".into())));
        assert!(read_reply("<html>", &asked, "en").is_err());
    }

    #[test]
    fn languages_are_read() {
        let program = r#"{"languages":["en-US","en-GB","de-AT","zh-HK","zh"]}"#;
        assert_eq!(read_languages(program), ["de", "en", "zh", "zh-TW"]);
        let server = r#"[{"code":"zt","name":"Chinese"},{"code":"nb"},{"code":"xx"}]"#;
        assert_eq!(read_languages(server), ["nb", "zh-TW"]);
        assert!(read_languages("<html>").is_empty());
    }

    #[test]
    fn only_the_last_question_is_answered() {
        let mut translation = Translation::default();
        assert!(!translation.is_waiting());
        translation.asked = Some(question("one"));
        translation.hear(question("other"), Err(Problem::Unknown));
        assert!(translation.is_waiting());
        translation.hear(question("one"), Err(Problem::Unknown));
        assert!(!translation.is_waiting() && translation.answered.is_some());
        translation.asked = Some(question("two"));
        assert!(translation.is_waiting(), "the old answer is still shown");
        translation.clear();
        assert!(!translation.is_waiting());
    }
}
