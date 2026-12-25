//! How one Oriel reaches the other that runs already: through a pipe that only the
//! same person can open.

use std::{
    ffi::c_void,
    fs::{File, OpenOptions},
    io,
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
};
use windows::{
    Win32::{
        Foundation::{ERROR_NO_DATA, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL},
        Security::{
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
                SDDL_REVISION_1,
            },
            GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
            TOKEN_USER, TokenUser,
        },
        Storage::FileSystem::{
            FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAGS_AND_ATTRIBUTES, PIPE_ACCESS_DUPLEX,
            SECURITY_IDENTIFICATION,
        },
        System::{
            Pipes::{
                ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
                PIPE_UNLIMITED_INSTANCES, WaitNamedPipeW,
            },
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
    },
    core::{HSTRING, Owned, PWSTR},
};

/// For how many milliseconds others may keep the pipe busy.
const PATIENCE: u32 = 2000;
/// How much fits into the pipe while the other end is not reading, in bytes.
const ROOM: u32 = 4096;

/// Reaches the Oriel that runs. If there is none, it is not found.
pub(crate) fn connect() -> io::Result<File> {
    reach(&path(&person()?))
}

fn reach(path: &str) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true);
    // Whoever made the pipe may see who is there, but not act in their name.
    options.security_qos_flags(SECURITY_IDENTIFICATION.0);
    loop {
        match options.open(path) {
            Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) => {
                let path = HSTRING::from(path);
                if !unsafe { WaitNamedPipeW(&path, PATIENCE) }.as_bool() {
                    return Err(error);
                }
            }
            done => return done,
        }
    }
}

/// Waits for those who connect.
pub(crate) struct Listener {
    path: HSTRING,
    /// Who may connect, in the language that the system has for this.
    rules: HSTRING,
    /// What the next one connects to.
    next: Option<OwnedHandle>,
}

impl Listener {
    /// Makes the pipe. This fails if there is one already.
    pub fn new() -> io::Result<Self> {
        let person = person()?;
        Self::open(&path(&person), &person)
    }

    fn open(path: &str, person: &str) -> io::Result<Self> {
        let mut listener = Self {
            path: HSTRING::from(path),
            // Everything is allowed for them, and nothing for anybody else.
            rules: HSTRING::from(format!("D:P(A;;GA;;;{person})")),
            next: None,
        };
        listener.next = Some(listener.end(FILE_FLAG_FIRST_PIPE_INSTANCE)?);
        Ok(listener)
    }

    /// Makes one more end for somebody to connect to.
    fn end(&self, flags: FILE_FLAGS_AND_ATTRIBUTES) -> io::Result<OwnedHandle> {
        let (mut allowed, version) = (PSECURITY_DESCRIPTOR::default(), SDDL_REVISION_1);
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &self.rules,
                version,
                &mut allowed,
                None,
            )?;
            let _allowed = Owned::new(HLOCAL(allowed.0));
            let rules = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: allowed.0,
                bInheritHandle: false.into(),
            };
            let end = CreateNamedPipeW(
                &self.path,
                PIPE_ACCESS_DUPLEX | flags,
                PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                ROOM,
                ROOM,
                0,
                Some(&rules),
            );
            if end.is_invalid() {
                return Err(io::Error::last_os_error());
            }
            Ok(OwnedHandle::from_raw_handle(end.0))
        }
    }

    /// Waits until somebody connects. What they say can be read from the file, and
    /// what is written to it is the answer.
    pub fn accept(&mut self) -> io::Result<File> {
        let end = match self.next.take() {
            Some(end) => end,
            None => self.end(FILE_FLAGS_AND_ATTRIBUTES::default())?,
        };
        if let Err(error) = unsafe { ConnectNamedPipe(HANDLE(end.as_raw_handle()), None) } {
            // They were here before, and may even be gone again.
            let early = [ERROR_PIPE_CONNECTED, ERROR_NO_DATA];
            if !early.iter().any(|early| early.to_hresult() == error.code()) {
                return Err(error.into());
            }
        }
        // Somebody else may come while this one is answered.
        self.next = self.end(FILE_FLAGS_AND_ATTRIBUTES::default()).ok();
        Ok(end.into())
    }
}

/// Where the pipe of a person is.
fn path(person: &str) -> String {
    format!(r"\\.\pipe\Oriel-{person}")
}

/// The number by which the system knows whoever runs this program.
fn person() -> io::Result<String> {
    // It fits: the struct points to the number, which is right behind it.
    let mut user = [0_usize; 32];
    let mut token = HANDLE::default();
    let mut text = PWSTR::null();
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let token = Owned::new(token);
        let to: *mut c_void = user.as_mut_ptr().cast();
        let mut size = size_of_val(&user) as u32;
        GetTokenInformation(*token, TokenUser, Some(to), size, &mut size)?;
        let user = &*to.cast::<TOKEN_USER>();
        ConvertSidToStringSidW(user.User.Sid, &mut text)?;
        let _text = Owned::new(HLOCAL(text.0.cast()));
        Ok(String::from_utf16_lossy(text.as_wide()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, ErrorKind, Read, Write},
        thread,
    };

    fn somewhere(what: &str) -> String {
        path(&format!("{what}-{}", std::process::id()))
    }

    #[test]
    fn what_is_said_is_answered() {
        let path = somewhere("answers");
        assert_eq!(reach(&path).unwrap_err().kind(), ErrorKind::NotFound);
        let mut listener = Listener::open(&path, &person().unwrap()).unwrap();
        let words = ["toggle", "hide", "läuft"];
        let answers = thread::spawn(move || {
            for _ in words {
                let mut end = listener.accept().unwrap();
                let mut said = String::new();
                BufReader::new(&end).read_line(&mut said).unwrap();
                end.write_all(said.to_uppercase().as_bytes()).unwrap();
            }
        });
        for word in words {
            let mut end = reach(&path).unwrap();
            writeln!(end, "{word}").unwrap();
            let mut answer = String::new();
            end.read_to_string(&mut answer).unwrap();
            assert_eq!(answer, format!("{}\n", word.to_uppercase()));
        }
        answers.join().unwrap();
        assert_eq!(reach(&path).unwrap_err().kind(), ErrorKind::NotFound);
    }

    #[test]
    fn nobody_waits_when_several_come_at_once() {
        let path = somewhere("several");
        let mut listener = Listener::open(&path, &person().unwrap()).unwrap();
        let first = reach(&path).unwrap();
        // The first one leaves before it is noticed.
        drop(first);
        assert_eq!(listener.accept().unwrap().read(&mut [0; 8]).unwrap(), 0);
        let _second = reach(&path).unwrap();
        let _answered = listener.accept().unwrap();
        let _third = reach(&path).unwrap();
        listener.accept().unwrap();
    }

    #[test]
    fn there_is_one_for_each_person() {
        let path = somewhere("one");
        let _listener = Listener::open(&path, &person().unwrap()).unwrap();
        assert!(Listener::open(&path, &person().unwrap()).is_err());
        assert!(person().unwrap().starts_with("S-1-"));
    }
}
