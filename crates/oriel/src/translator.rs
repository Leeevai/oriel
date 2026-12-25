//! Has text translated, on a thread of its own.
//!
//! On macOS a small program does it, which uses what the system has for that. It
//! runs only while somebody translates. Or it is a server that the person chose.

use crate::web;
use oriel_core::translate::{self, Answer, Problem, Question};
use oriel_platform::{Message, Proxy};
use std::{
    io::{self, BufRead as _, BufReader, Write as _},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    time::Duration,
};

/// The program that translates on macOS.
const PROGRAM: &str = "oriel-translate";
/// How long it stays after the last question.
const IDLE: Duration = Duration::from_secs(30);
/// How long to wait for an answer from it. The first one takes longest.
const PATIENCE: Duration = Duration::from_secs(45);
/// The longest answer of a server, in bytes.
const LONGEST: u32 = 5_000_000;

/// Who translates.
#[derive(Clone, Debug, PartialEq)]
pub enum Means {
    Program(PathBuf),
    /// A server that speaks the language of LibreTranslate.
    Server {
        address: String,
        key: String,
    },
    Nobody,
}

impl Means {
    /// The server that is in the settings, or else what comes with Oriel.
    pub fn find(address: &str, key: &str) -> Self {
        if !address.is_empty() {
            let (address, key) = (address.to_owned(), key.to_owned());
            return Self::Server { address, key };
        }
        find_program().map_or(Self::Nobody, Self::Program)
    }
}

/// The program is next to this one, or in its bundle.
fn find_program() -> Option<PathBuf> {
    let program = oriel_platform::program().ok()?;
    let folder = program.parent()?;
    let places = [
        folder.join(PROGRAM),
        folder.join("../Helpers").join(PROGRAM),
    ];
    places.into_iter().find(|path| path.is_file())
}

/// The languages of the person that can be chosen, the most important one first.
pub fn own_languages() -> Vec<&'static str> {
    let mut own = Vec::new();
    for language in sys_locale::get_locales() {
        own.extend(translate::known(&language).filter(|code| !own.contains(code)));
    }
    if own.is_empty() {
        own.push("en");
    }
    own
}

/// Something to do for the thread.
enum Job {
    /// Say which languages there are.
    Languages(Means),
    Translate(Question, Means),
}

/// The thread that has text translated, once there was something to translate.
#[derive(Default)]
pub struct Translator {
    jobs: Option<Sender<Job>>,
}

impl Translator {
    /// Asks for a translation. The answer comes as a message. Whatever was asked
    /// before and has not begun is forgotten.
    pub fn ask(&mut self, question: Question, means: Means, proxy: Proxy) {
        self.give(Job::Translate(question, means), proxy);
    }

    /// Asks which languages there are, and has everything ready for a question.
    pub fn prepare(&mut self, means: Means, proxy: Proxy) {
        self.give(Job::Languages(means), proxy);
    }

    fn give(&mut self, job: Job, proxy: Proxy) {
        let jobs = self.jobs.get_or_insert_with(|| {
            let (send, receive) = channel();
            std::thread::Builder::new()
                .name("translator".into())
                .spawn(move || work(&receive, &proxy))
                .ok();
            send
        });
        jobs.send(job).ok();
    }
}

/// Answers questions until nobody can ask any more.
fn work(jobs: &Receiver<Job>, proxy: &Proxy) {
    let mut helper: Option<Helper> = None;
    loop {
        let next = if helper.is_some() {
            jobs.recv_timeout(IDLE)
        } else {
            jobs.recv().map_err(RecvTimeoutError::from)
        };
        let job = match next {
            Ok(job) => job,
            Err(RecvTimeoutError::Timeout) => {
                helper = None;
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let mut last = None;
        for job in std::iter::once(job).chain(jobs.try_iter()) {
            match job {
                Job::Languages(means) => {
                    let languages = find_languages(&mut helper, &means);
                    proxy.send(Message::Languages(languages));
                }
                // While somebody types, only the last question matters.
                Job::Translate(question, means) => last = Some((question, means)),
            }
        }
        if let Some((question, means)) = last {
            let answer = match &means {
                Means::Program(path) => ask_helper(&mut helper, Command::new(path), &question),
                Means::Server { address, key } => ask_server(address, key, &question),
                Means::Nobody => Err(Problem::Nobody),
            };
            proxy.send(Message::Translated { question, answer });
        }
    }
}

/// The languages that somebody can translate. If nobody says, there are none.
fn find_languages(helper: &mut Option<Helper>, means: &Means) -> Vec<&'static str> {
    let answer = match means {
        Means::Program(path) => {
            if helper.is_none() {
                *helper = Helper::start(Command::new(path)).ok();
            }
            let helper = helper.as_mut();
            helper.and_then(|helper| helper.say(translate::LANGUAGES_PLEASE))
        }
        Means::Server { address, .. } => {
            let url = web::option("url", &format!("{}/languages", base(address)));
            let limit = format!("max-filesize = {LONGEST}\n");
            let reply = web::curl(&(url + &limit)).ok();
            reply.map(|reply| String::from_utf8_lossy(&reply).into_owned())
        }
        Means::Nobody => None,
    };
    answer.map_or(Vec::new(), |answer| translate::read_languages(&answer))
}

/// The program while it runs.
struct Helper {
    child: Child,
    input: ChildStdin,
    /// What it says, line by line.
    lines: Receiver<String>,
}

impl Helper {
    fn start(mut command: Command) -> io::Result<Self> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(io::ErrorKind::BrokenPipe.into());
        };
        let (send, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            input,
            lines,
        })
    }

    /// Asks it something. There is no answer if it does not work any more.
    fn ask(&mut self, question: &Question) -> Option<Answer> {
        translate::read(&self.say(&translate::write(question))?)
    }

    /// Gives it a line, and returns the one that comes back.
    fn say(&mut self, line: &str) -> Option<String> {
        writeln!(self.input, "{line}").ok()?;
        self.input.flush().ok()?;
        self.lines.recv_timeout(PATIENCE).ok()
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

fn ask_helper(helper: &mut Option<Helper>, command: Command, question: &Question) -> Answer {
    if helper.is_none() {
        let started = Helper::start(command);
        *helper = Some(started.map_err(|error| Problem::Other(error.to_string()))?);
    }
    let answer = helper.as_mut().and_then(|helper| helper.ask(question));
    answer.unwrap_or_else(|| {
        // The next question starts another one.
        *helper = None;
        Err(Problem::Other("The translation did not work".into()))
    })
}

/// The address of a server, however somebody wrote it.
fn base(address: &str) -> String {
    let address = address.trim_end_matches('/');
    let address = address.strip_suffix("/translate").unwrap_or(address);
    if address.contains("://") {
        address.into()
    } else {
        format!("https://{address}")
    }
}

fn ask_server(address: &str, key: &str, question: &Question) -> Answer {
    let address = format!("{}/translate", base(address));
    let ask = |to: &str| {
        let body = translate::write_request(question, to, key);
        let options = web::option("url", &address)
            + &web::option("header", "Content-Type: application/json")
            + &web::option("data-raw", &body)
            + &format!("max-filesize = {LONGEST}\n");
        let reply = web::curl(&options).map_err(Problem::Other)?;
        translate::read_reply(&String::from_utf8_lossy(&reply), question, to)
    };
    // Text that is in the wanted language already goes into the second one.
    if question.from.as_ref() == Some(&question.to) {
        return ask(&question.second);
    }
    let answer = ask(&question.to)?;
    if answer.from == question.to && question.second != question.to {
        return ask(&question.second);
    }
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Read as _, net::TcpListener, thread::JoinHandle};

    fn question(text: &str) -> Question {
        Question {
            text: text.into(),
            from: None,
            to: "en".into(),
            second: "es".into(),
        }
    }

    /// A server that gives these replies, one after the other. Returns its address,
    /// and what it was asked once all replies are given.
    fn serve(replies: Vec<&'static str>) -> (String, JoinHandle<Vec<String>>) {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", server.local_addr().unwrap());
        let serving = std::thread::spawn(move || {
            let answer = |reply: &str| {
                let (stream, _) = server.accept().unwrap();
                let mut reader = BufReader::new(&stream);
                let (mut length, mut line) = (0, String::new());
                while reader.read_line(&mut line).is_ok_and(|read| read > 2) {
                    let header = line.to_lowercase();
                    if let Some(value) = header.strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                    line.clear();
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}", reply.len());
                write!(&stream, "{head}\r\nConnection: close\r\n\r\n{reply}").unwrap();
                String::from_utf8(body).unwrap()
            };
            replies.into_iter().map(answer).collect()
        });
        (address, serving)
    }

    #[test]
    fn servers_translate() {
        let reply = r#"{"detectedLanguage":{"language":"de"},"translatedText":"Good \"day\""}"#;
        let (address, serving) = serve(vec![reply]);
        let answer = ask_server(&address, "secret", &question("Guten\n\"Tag\" \\")).unwrap();
        assert_eq!(
            (answer.text.as_str(), answer.from.as_str()),
            ("Good \"day\"", "de")
        );
        let asked = serving.join().unwrap();
        assert!(
            asked[0].contains(r#""q":"Guten\n\"Tag\" \\""#),
            "{}",
            asked[0]
        );
        assert!(asked[0].contains(r#""api_key":"secret""#));
    }

    #[test]
    fn text_in_the_wanted_language_goes_into_the_second() {
        let (address, serving) = serve(vec![
            r#"{"detectedLanguage":{"language":"en"},"translatedText":"Hello"}"#,
            r#"{"detectedLanguage":{"language":"en"},"translatedText":"Hola"}"#,
        ]);
        let answer = ask_server(&address, "", &question("Hello")).unwrap();
        assert_eq!((answer.text.as_str(), answer.to.as_str()), ("Hola", "es"));
        assert!(serving.join().unwrap()[1].contains(r#""target":"es""#));
    }

    #[test]
    fn servers_know_their_languages() {
        let (address, serving) = serve(vec![r#"[{"code":"de"},{"code":"en"},{"code":"zt"}]"#]);
        let key = String::new();
        let found = find_languages(&mut None, &Means::Server { address, key });
        assert_eq!(found, ["de", "en", "zh-TW"]);
        serving.join().unwrap();
    }

    #[test]
    fn addresses_are_written_in_many_ways() {
        for address in [
            "a.org",
            "a.org/",
            "https://a.org/translate",
            "https://a.org",
        ] {
            assert_eq!(base(address), "https://a.org");
        }
        assert_eq!(base("http://localhost:5000"), "http://localhost:5000");
    }

    #[test]
    fn a_server_that_is_gone_says_so() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", server.local_addr().unwrap());
        drop(server);
        let answer = ask_server(&address, "", &question("Hello"));
        assert!(matches!(answer, Err(Problem::Other(_))), "{answer:?}");
    }

    #[cfg(unix)]
    fn script(text: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", text]);
        command
    }

    #[cfg(unix)]
    #[test]
    fn the_program_answers_one_question_after_the_other() {
        let text = r#"while read -r line; do echo '{"text":"Hi","from":"de","to":"en"}'; done"#;
        let mut helper = None;
        for _ in 0..3 {
            let answer = ask_helper(&mut helper, script(text), &question("Hallo"));
            assert_eq!(answer.unwrap().text, "Hi");
        }
        let id = helper.as_ref().map(|helper| helper.child.id());
        assert!(id.is_some(), "it is still there for the next one");
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_ends_is_started_again() {
        let mut helper = None;
        let answer = ask_helper(&mut helper, script("exit 1"), &question("Hallo"));
        assert!(answer.is_err() && helper.is_none());
        let good = r#"read -r line; echo '{"problem":"unknown"}'; read -r line"#;
        let answer = ask_helper(&mut helper, script(good), &question("123"));
        assert_eq!(answer, Err(Problem::Unknown));
    }

    #[test]
    fn a_server_comes_before_the_program() {
        let server = Means::Server {
            address: "a.org".into(),
            key: String::new(),
        };
        assert_eq!(Means::find("a.org", ""), server);
    }
}
