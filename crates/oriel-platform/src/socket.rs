//! How one Oriel reaches the other that runs already on macOS and Linux: through a
//! socket in a folder that only the same person can open.

use std::{
    fs::{self, DirBuilder, Permissions},
    io::{self, ErrorKind},
    os::unix::{
        fs::{DirBuilderExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    time::Duration,
};

/// How long the other end has for every part of what it says.
const PATIENCE: Duration = Duration::from_secs(3);

/// Reaches the Oriel that runs. If there is none, that fails.
pub(crate) fn connect(folder: &Path) -> io::Result<UnixStream> {
    patient(UnixStream::connect(path(folder))?)
}

/// Waits for those who connect.
pub(crate) struct Listener {
    socket: UnixListener,
}

impl Listener {
    /// Makes the socket. This fails if somebody answers there already.
    pub fn new(folder: &Path) -> io::Result<Self> {
        if connect(folder).is_ok() {
            return Err(ErrorKind::AddrInUse.into());
        }
        // One that nobody answers was left behind by a program that was killed.
        close(folder);
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
        let path = path(folder);
        let socket = UnixListener::bind(&path)?;
        fs::set_permissions(&path, Permissions::from_mode(0o600))?;
        Ok(Self { socket })
    }

    /// Waits until somebody connects. What they say can be read, and what is
    /// written is the answer.
    pub fn accept(&mut self) -> io::Result<UnixStream> {
        patient(self.socket.accept()?.0)
    }
}

/// Takes the socket away, so that nobody tries to connect to it.
pub(crate) fn close(folder: &Path) {
    fs::remove_file(path(folder)).ok();
}

fn patient(stream: UnixStream) -> io::Result<UnixStream> {
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    Ok(stream)
}

fn path(folder: &Path) -> PathBuf {
    folder.join("oriel.sock")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_listens() {
        // The whole path of a socket has to fit into about a hundred letters.
        let folder = PathBuf::from(format!("/tmp/oriel-socket-{}", std::process::id()));
        assert!(connect(&folder).is_err());
        let first = Listener::new(&folder).unwrap();
        let mode = fs::metadata(path(&folder)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let second = Listener::new(&folder).err().map(|error| error.kind());
        assert_eq!(second, Some(ErrorKind::AddrInUse));
        drop(first);
        assert!(path(&folder).exists(), "it stays when a program is killed");
        // A program that another test starts has it open too, until it really runs.
        let mut tries = 0..500;
        while connect(&folder).is_ok() && tries.next().is_some() {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(connect(&folder).is_err());
        assert!(Listener::new(&folder).is_ok());
        close(&folder);
        assert!(!path(&folder).exists());
        fs::remove_dir(&folder).unwrap();
    }
}
