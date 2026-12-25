//! How a command such as `oriel next` gets to the Oriel that runs already.

use crate::{Folders, Message, Proxy};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::Path,
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::Duration,
};

#[cfg(unix)]
use crate::socket::Listener;
#[cfg(windows)]
use crate::windows::pipe::Listener;

/// How long the program has to do what it was asked for.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long to wait after somebody could not be heard, at first and at most. If it
/// happens again and again, the wait gets longer each time.
const PAUSES: (Duration, Duration) = (Duration::from_millis(20), Duration::from_secs(60));
/// Nobody asks for something longer than this, in bytes.
const LONGEST: u64 = 4 << 20;

/// What became of something that was asked for: what there is to say about it, or
/// why it could not be done.
pub type Said = Result<String, String>;

/// Asks the Oriel that runs. The error says that there is none.
pub fn ask(folders: &Folders, words: &[String]) -> io::Result<Said> {
    let mut stream = connect(&folders.runtime)?;
    let mut question = serde_json::to_vec(words)?;
    question.push(b'\n');
    stream.write_all(&question)?;
    let mut answer = String::new();
    BufReader::new(stream.take(LONGEST)).read_line(&mut answer)?;
    // One that was asked to quit may be gone before it can say so.
    if answer.is_empty() {
        return Ok(Ok(answer));
    }
    Ok(serde_json::from_str(&answer)?)
}

#[cfg(unix)]
fn connect(folder: &Path) -> io::Result<impl Read + Write> {
    crate::socket::connect(folder)
}

#[cfg(unix)]
fn listener(folder: &Path) -> io::Result<Listener> {
    Listener::new(folder)
}

/// Pipes are not in a folder. The system has one place for all of them.
#[cfg(windows)]
fn connect(_: &Path) -> io::Result<impl Read + Write> {
    crate::windows::pipe::connect()
}

#[cfg(windows)]
fn listener(_: &Path) -> io::Result<Listener> {
    // The system does not let anybody else make a pipe that is there already.
    let taken = |error: io::Error| match error.kind() {
        io::ErrorKind::PermissionDenied => io::ErrorKind::AddrInUse.into(),
        _ => error,
    };
    Listener::new().map_err(taken)
}

/// Where others can ask this program for something.
pub struct Line {
    listener: Option<Listener>,
    /// Where the socket is.
    #[cfg(unix)]
    folder: std::path::PathBuf,
}

/// Takes the answer to whoever asked.
#[derive(Debug)]
pub struct Answer(Sender<Said>);

impl Answer {
    /// An answer, and the place where it arrives.
    pub fn new() -> (Self, Receiver<Said>) {
        let (sender, arrives) = channel();
        (Self(sender), arrives)
    }

    /// Answers.
    pub fn give(self, said: Said) {
        self.0.send(said).ok();
    }
}

impl Line {
    /// Opens the line. This fails if another Oriel has it.
    pub fn open(folders: &Folders) -> io::Result<Self> {
        Ok(Self {
            listener: Some(listener(&folders.runtime)?),
            #[cfg(unix)]
            folder: folders.runtime.clone(),
        })
    }

    /// Sends everything that is asked for as a [`Message::Words`], until the
    /// program ends.
    pub fn listen(&mut self, proxy: Proxy) {
        let Some(mut listener) = self.listener.take() else {
            return;
        };
        let work = move || {
            let mut pause = PAUSES.0;
            loop {
                match listener.accept() {
                    Ok(stream) => {
                        pause = PAUSES.0;
                        if let Err(error) = answer(stream, &proxy) {
                            eprintln!("oriel: could not answer a command: {error}");
                        }
                    }
                    // Often, whoever it was is just gone already.
                    Err(_) => {
                        thread::sleep(pause);
                        pause = (pause * 2).min(PAUSES.1);
                    }
                }
            }
        };
        thread::Builder::new().name("line".into()).spawn(work).ok();
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        #[cfg(unix)]
        crate::socket::close(&self.folder);
    }
}

/// Hands on what somebody asks for, and takes the answer back to them.
fn answer(stream: impl Read + Write, proxy: &Proxy) -> io::Result<()> {
    let mut stream = BufReader::new(stream);
    let mut question = String::new();
    stream.by_ref().take(LONGEST).read_line(&mut question)?;
    // Who says nothing only wanted to know whether somebody is here.
    if question.is_empty() {
        return Ok(());
    }
    let words = serde_json::from_str(&question)?;
    let (answer, arrives) = Answer::new();
    proxy.send(Message::Words { words, answer });
    let said = arrives.recv_timeout(PATIENCE);
    let said = said.unwrap_or_else(|_| Err("Oriel is busy and did not answer".into()));
    let mut said = serde_json::to_vec(&said)?;
    said.push(b'\n');
    stream.get_mut().write_all(&said)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn words_go_there_and_an_answer_comes_back() {
        let root = format!("/tmp/oriel-line-{}", std::process::id());
        let folders = Folders::under(Path::new(&root));
        let words = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<_>>();
        assert!(ask(&folders, &words("next")).is_err(), "nobody is there");
        let mut line = Line::open(&folders).unwrap();
        let second = Line::open(&folders).err().map(|error| error.kind());
        assert_eq!(second, Some(io::ErrorKind::AddrInUse), "there is only one");
        line.listen(Proxy::new(|message| {
            let Message::Words { words, answer } = message else {
                panic!("nothing else is sent");
            };
            match words[0].as_str() {
                "fail" => answer.give(Err("it could not\nbe done".into())),
                "quit" => drop(answer),
                _ => answer.give(Ok(words.join("+"))),
            }
        }));
        let said = |text: &str| ask(&folders, &words(text)).unwrap();
        assert_eq!(said("set a.b c\nd"), Ok("set+a.b+c\nd".into()));
        assert_eq!(said("fail"), Err("it could not\nbe done".into()));
        assert!(said("quit").is_err(), "it did not answer");
        drop(line);
        // The system takes a pipe away when the program is gone, and not before.
        if cfg!(unix) {
            assert!(ask(&folders, &words("next")).is_err());
            std::fs::remove_dir_all(root).unwrap();
        }
    }
}
