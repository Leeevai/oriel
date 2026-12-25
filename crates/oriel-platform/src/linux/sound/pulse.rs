//! The part of PulseAudio's own protocol that says how loud it is.
//!
//! Every packet has five numbers in front: how long it is, a channel, which is always the
//! same here, and three that are only for sound. In it, every value has a letter in front
//! that says what it is. The first two are what the packet is for, and which question it
//! belongs to.

use std::{
    fs,
    io::{self, ErrorKind, Read, Write},
    os::unix::net::UnixStream,
};

/// The version that answers are to have. Every server knows it.
const VERSION: u32 = 32;
/// The channel for everything but sound.
const CONTROL: u32 = u32::MAX;
/// Stands for "none".
const NONE: u32 = u32::MAX;
/// The volume at which a device is as loud as it can be by itself.
const FULL: f32 = 65536.0;
/// Nothing that is asked here has an answer with more bytes.
const LARGEST: usize = 1 << 20;

// What packets are for.
const ERROR: u32 = 0;
const REPLY: u32 = 2;
const AUTH: u32 = 8;
const SET_CLIENT_NAME: u32 = 9;
const GET_SINK_INFO: u32 = 21;
const SUBSCRIBE: u32 = 35;
const SUBSCRIBE_EVENT: u32 = 66;

/// The error for something that does not exist.
const NO_ENTITY: u32 = 5;

/// Changes to devices, and to which of them is used.
const DEVICES: u32 = 0x01 | 0x80;

/// A device that sound goes to.
#[derive(Debug, PartialEq)]
pub(super) struct Sink {
    pub name: String,
    pub description: String,
    /// The plug in use, as people call it, if it has several.
    pub port: Option<String>,
    /// How loud it is, where 1 is all that it has by itself.
    pub volume: f32,
    pub muted: bool,
}

/// A connection to the server.
pub(super) struct Client {
    stream: UnixStream,
    /// The number of the last question.
    asked: u32,
    /// Whether something has changed since the last look.
    changed: bool,
}

impl Client {
    pub fn new(stream: UnixStream) -> io::Result<Self> {
        let mut client = Self {
            stream,
            asked: 0,
            changed: false,
        };
        // Whoever runs the server is known by the connection already.
        client.ask(AUTH, &Words::default().number(VERSION).bytes(&cookie()))?;
        let name = Words::default().list(&[("application.name", "Oriel")]);
        client.ask(SET_CLIENT_NAME, &name)?;
        client.ask(SUBSCRIBE, &Words::default().number(DEVICES))?;
        Ok(client)
    }

    /// The device that is used now, if there is any.
    pub fn sink(&mut self) -> io::Result<Option<Sink>> {
        self.changed = false;
        let which = Words::default().number(NONE).text("@DEFAULT_SINK@");
        match self.ask(GET_SINK_INFO, &which) {
            Ok(answer) => {
                let sink = Reader(&answer).sink();
                sink.map(Some).ok_or(ErrorKind::InvalidData.into())
            }
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Waits until something changes.
    pub fn wait(&mut self) -> io::Result<()> {
        while !self.changed {
            self.hear()?;
        }
        Ok(())
    }

    /// Asks something, and waits for the answer.
    fn ask(&mut self, what: u32, words: &Words) -> io::Result<Vec<u8>> {
        self.asked += 1;
        let question = Words::default().number(what).number(self.asked);
        let length = (question.0.len() + words.0.len()) as u32;
        let mut packet = Vec::new();
        for number in [length, CONTROL, 0, 0, 0] {
            packet.extend(number.to_be_bytes());
        }
        packet.extend(&question.0);
        packet.extend(&words.0);
        self.stream.write_all(&packet)?;
        loop {
            if let Some((kind, number, answer)) = self.hear()?
                && number == self.asked
            {
                return match kind {
                    REPLY => Ok(answer),
                    _ if Reader(&answer).number() == Some(NO_ENTITY) => {
                        Err(ErrorKind::NotFound.into())
                    }
                    _ => Err(ErrorKind::PermissionDenied.into()),
                };
            }
        }
    }

    /// Reads the next packet: whether it is an answer or an error, to which question, and the
    /// rest of it.
    fn hear(&mut self) -> io::Result<Option<(u32, u32, Vec<u8>)>> {
        let mut head = [0; 20];
        self.stream.read_exact(&mut head)?;
        let [a, b, c, d, e, f, g, h, ..] = head;
        let length = u32::from_be_bytes([a, b, c, d]) as usize;
        if length > LARGEST {
            return Err(ErrorKind::InvalidData.into());
        }
        let mut body = vec![0; length];
        self.stream.read_exact(&mut body)?;
        if u32::from_be_bytes([e, f, g, h]) != CONTROL {
            return Ok(None);
        }
        let mut reader = Reader(&body);
        let (kind, number) = (reader.number(), reader.number());
        self.changed |= kind == Some(SUBSCRIBE_EVENT);
        let rest = reader.0.to_vec();
        Ok(kind
            .zip(number)
            .filter(|(kind, _)| [ERROR, REPLY].contains(kind))
            .map(|(kind, number)| (kind, number, rest)))
    }
}

/// What proves to an older server that this is the same person.
fn cookie() -> Vec<u8> {
    let home = std::env::var("HOME").unwrap_or_default();
    let known = [".config/pulse/cookie", ".pulse-cookie"];
    let mut found = known
        .iter()
        .filter_map(|name| fs::read(format!("{home}/{name}")).ok());
    found
        .find(|cookie| cookie.len() == 256)
        .unwrap_or(vec![0; 256])
}

/// What is said to the server.
#[derive(Default)]
struct Words(Vec<u8>);

impl Words {
    fn number(mut self, number: u32) -> Self {
        self.0.push(b'L');
        self.0.extend(number.to_be_bytes());
        self
    }

    fn text(mut self, text: &str) -> Self {
        self.0.push(b't');
        self.0.extend(text.as_bytes());
        self.0.push(0);
        self
    }

    fn bytes(mut self, bytes: &[u8]) -> Self {
        self.0.push(b'x');
        self.0.extend((bytes.len() as u32).to_be_bytes());
        self.0.extend(bytes);
        self
    }

    fn list(mut self, properties: &[(&str, &str)]) -> Self {
        self.0.push(b'P');
        for (name, value) in properties {
            let value = [value.as_bytes(), &[0]].concat();
            self = self.text(name).number(value.len() as u32).bytes(&value);
        }
        self.0.push(b'N');
        self
    }
}

/// What the server says. It is `None` from where that is not what was expected.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some(taken)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|taken| taken[0])
    }

    /// Goes past the letter in front of a value.
    fn letter(&mut self, letter: u8) -> Option<()> {
        (self.byte()? == letter).then_some(())
    }

    fn word(&mut self) -> Option<u32> {
        let taken = self.take(4)?.try_into().ok()?;
        Some(u32::from_be_bytes(taken))
    }

    fn number(&mut self) -> Option<u32> {
        self.letter(b'L')?;
        self.word()
    }

    fn truth(&mut self) -> Option<bool> {
        match self.byte()? {
            b'1' => Some(true),
            b'0' => Some(false),
            _ => None,
        }
    }

    /// Text, or an empty one if there is none.
    fn text(&mut self) -> Option<String> {
        match self.byte()? {
            b'N' => Some(String::new()),
            b't' => {
                let length = self.0.iter().position(|byte| *byte == 0)?;
                let text = self.take(length + 1)?;
                Some(String::from_utf8_lossy(&text[..length]).into_owned())
            }
            _ => None,
        }
    }

    /// Goes past a list of names with values.
    fn list(&mut self) -> Option<()> {
        self.letter(b'P')?;
        while self.0.first() != Some(&b'N') {
            self.text()?;
            self.number()?;
            self.letter(b'x')?;
            let length = self.word()?;
            self.take(length as usize)?;
        }
        self.letter(b'N')
    }

    fn sink(&mut self) -> Option<Sink> {
        self.number()?;
        let (name, description) = (self.text()?, self.text()?);
        // What samples look like.
        self.letter(b'a')?;
        self.take(6)?;
        // Which channels there are.
        self.letter(b'm')?;
        let channels = self.byte()?;
        self.take(channels.into())?;
        // The module that made it.
        self.number()?;
        self.letter(b'v')?;
        let channels = self.byte()?;
        let volumes = (0..channels)
            .map(|_| self.word())
            .collect::<Option<Vec<_>>>()?;
        let muted = self.truth()?;
        // Where to listen to it, how late it is, its driver, its features, and more.
        self.number()?;
        self.text()?;
        self.letter(b'U')?;
        self.take(8)?;
        self.text()?;
        self.number()?;
        self.list()?;
        self.letter(b'U')?;
        self.take(8)?;
        // The volume that it had at first, whether it runs, its steps, and its card.
        self.letter(b'V')?;
        self.word()?;
        self.number()?;
        self.number()?;
        self.number()?;
        let ports = self.number()?;
        let mut names = Vec::new();
        for _ in 0..ports {
            names.push((self.text()?, self.text()?));
            // How much it matters, and whether something is plugged in.
            self.number()?;
            self.number()?;
        }
        let port = self.text()?;
        let port = names.into_iter().find(|(name, _)| *name == port);
        Some(Sink {
            name,
            description,
            port: port.map(|(_, description)| description),
            volume: volumes.into_iter().max().unwrap_or_default() as f32 / FULL,
            muted,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    impl Words {
        fn raw(mut self, bytes: &[u8]) -> Self {
            self.0.extend(bytes);
            self
        }
    }

    /// A device with two plugs, the way that a server describes it.
    fn speakers(volume: u32, port: &str) -> Words {
        Words::default()
            .number(3)
            .text("alsa_output.pci")
            .text("Built-in Audio Analog Stereo")
            .raw(&[b'a', 3, 2, 0, 0, 0xBB, 0x80])
            .raw(&[b'm', 2, 1, 2])
            .number(NONE)
            .raw(&[b'v', 2])
            .raw(&(volume / 2).to_be_bytes())
            .raw(&volume.to_be_bytes())
            .raw(b"0")
            .number(4)
            .text("alsa_output.pci.monitor")
            .raw(&[b'U', 0, 0, 0, 0, 0, 0, 0, 9])
            .raw(b"N")
            .number(0x25)
            .list(&[
                ("device.class", "sound"),
                ("device.icon_name", "audio-card"),
            ])
            .raw(&[b'U', 0, 0, 0, 0, 0, 0, 0, 9])
            .raw(b"V")
            .raw(&65536_u32.to_be_bytes())
            .number(2)
            .number(65537)
            .number(0)
            .number(2)
            .text("analog-output-speaker")
            .text("Speakers")
            .number(10000)
            .number(0)
            .text("analog-output-headphones")
            .text("Headphones")
            .number(9900)
            .number(2)
            .text(port)
            .raw(&[b'B', 0])
    }

    fn sink(volume: f32, port: &str) -> Sink {
        Sink {
            name: "alsa_output.pci".into(),
            description: "Built-in Audio Analog Stereo".into(),
            port: Some(port.into()),
            volume,
            muted: false,
        }
    }

    #[test]
    fn a_device_is_read_and_half_of_one_is_not() {
        let whole = speakers(32768, "analog-output-headphones").0;
        assert_eq!(Reader(&whole).sink(), Some(sink(0.5, "Headphones")));
        // What comes last is not needed.
        for length in 0..whole.len() - 2 {
            assert_eq!(Reader(&whole[..length]).sink(), None, "{length}");
        }
    }

    /// Reads what the client asks: what for, and the number of the question.
    fn question(stream: &mut UnixStream) -> Option<(u32, u32)> {
        let mut head = [0; 20];
        stream.read_exact(&mut head).ok()?;
        let mut body = vec![0; u32::from_be_bytes(head[..4].try_into().unwrap()) as usize];
        stream.read_exact(&mut body).unwrap();
        let mut reader = Reader(&body);
        reader.number().zip(reader.number())
    }

    fn say(stream: &mut UnixStream, kind: u32, number: u32, words: &Words) {
        let start = Words::default().number(kind).number(number);
        let body = [start.0, words.0.clone()].concat();
        for number in [body.len() as u32, CONTROL, 0, 0, 0] {
            stream.write_all(&number.to_be_bytes()).unwrap();
        }
        stream.write_all(&body).unwrap();
    }

    #[test]
    fn changes_are_heard_of_also_in_the_middle_of_an_answer() {
        let (near, mut far) = UnixStream::pair().unwrap();
        let server = thread::spawn(move || {
            let mut looks = 0;
            while let Some((what, number)) = question(&mut far) {
                let change = Words::default().number(0x10).number(3);
                match what {
                    GET_SINK_INFO => {
                        looks += 1;
                        let volume = [32768, 65536, 98304][looks - 1];
                        if looks < 3 {
                            say(&mut far, SUBSCRIBE_EVENT, NONE, &change);
                        }
                        let port = "analog-output-speaker";
                        say(&mut far, REPLY, number, &speakers(volume, port));
                    }
                    AUTH => say(&mut far, REPLY, number, &Words::default().number(35)),
                    _ => say(&mut far, REPLY, number, &Words::default()),
                }
            }
            looks
        });
        let mut client = Client::new(near).unwrap();
        for volume in [0.5, 1.0, 1.5] {
            assert_eq!(client.sink().unwrap(), Some(sink(volume, "Speakers")));
            if volume < 1.5 {
                client.wait().unwrap();
            }
        }
        drop(client);
        assert_eq!(server.join().unwrap(), 3);
    }

    #[test]
    fn there_may_be_no_device() {
        let (near, mut far) = UnixStream::pair().unwrap();
        let server = thread::spawn(move || {
            while let Some((what, number)) = question(&mut far) {
                let (kind, words) = match what {
                    GET_SINK_INFO => (ERROR, Words::default().number(NO_ENTITY)),
                    _ => (REPLY, Words::default()),
                };
                say(&mut far, kind, number, &words);
            }
        });
        assert_eq!(Client::new(near).unwrap().sink().unwrap(), None);
        server.join().unwrap();
    }

    #[test]
    fn a_server_may_refuse() {
        let (near, mut far) = UnixStream::pair().unwrap();
        let server = thread::spawn(move || {
            let (_, number) = question(&mut far).unwrap();
            say(&mut far, ERROR, number, &Words::default().number(1));
        });
        let refused = Client::new(near).err().map(|error| error.kind());
        assert_eq!(refused, Some(ErrorKind::PermissionDenied));
        server.join().unwrap();
    }
}
