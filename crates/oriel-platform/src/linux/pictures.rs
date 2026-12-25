//! Pictures of files and applications, made on a thread of their own.

use super::{entries, formats, icons, icons::Icons};
use crate::{Message, Proxy};
use oriel_draw::Picture;
use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::Duration,
};

/// Without a request for this long, the thread ends and forgets what it knows.
const PATIENCE: Duration = Duration::from_secs(20);
/// Larger files are not read only to show what they look like.
const LARGEST: u64 = 64 << 20;

/// Asks for pictures, from a thread that is there while it is needed.
#[derive(Default)]
pub(crate) struct Pictures {
    requests: Option<Sender<(String, usize)>>,
}

impl Pictures {
    /// Asks for a picture that is at most `side` pixels wide and high. It comes as
    /// [`Message::FilePicture`].
    pub fn ask(&mut self, path: &str, side: usize, proxy: Proxy) {
        let mut request = (path.to_owned(), side);
        if let Some(requests) = &self.requests {
            match requests.send(request) {
                Ok(()) => return,
                Err(back) => request = back.0,
            }
        }
        let (requests, inbox) = channel();
        requests.send(request).ok();
        self.requests = Some(requests);
        let run = move || answer(&inbox, &proxy);
        thread::Builder::new()
            .name("pictures".into())
            .spawn(run)
            .ok();
    }
}

fn answer(inbox: &Receiver<(String, usize)>, proxy: &Proxy) {
    let folders = entries::data_folders();
    let mut themes = None;
    while let Ok((path, side)) = inbox.recv_timeout(PATIENCE) {
        let picture = if path.ends_with(".desktop") {
            let themes = themes.get_or_insert_with(|| Icons::load(&folders));
            application(&folders, themes, &path, side)
        } else {
            file(Path::new(&path), side)
        };
        proxy.send(Message::FilePicture { path, picture });
    }
}

fn application(data: &[PathBuf], themes: &Icons, path: &str, side: usize) -> Option<Picture> {
    let name = Path::new(path).file_stem()?.to_str()?;
    let entry = entries::read(Path::new(path)).or_else(|| entries::find(data, name))?;
    icons::read(&themes.find(&entry.icon, side as u32)?, side)
}

/// What a file looks like, if it is a picture or somebody made a picture of it.
fn file(path: &Path, side: usize) -> Option<Picture> {
    let about = fs::metadata(path).ok()?;
    if !about.is_file() {
        return None;
    }
    let made = thumbnail(path, side).filter(|made| {
        let time = |file: &Path| fs::metadata(file)?.modified();
        matches!((time(made), about.modified()), (Ok(made), Ok(file)) if made >= file)
    });
    if let Some(picture) = made.and_then(|made| icons::read(&made, side)) {
        return Some(picture);
    }
    let end = path.extension()?.to_str()?.to_lowercase();
    let known = [
        "png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff", "webp", "svg",
    ];
    let read = known.contains(&end.as_str()) && about.len() <= LARGEST;
    read.then(|| icons::read(path, side)).flatten()
}

/// Where file managers keep their pictures of a file.
fn thumbnail(path: &Path, side: usize) -> Option<PathBuf> {
    let cache = env::var_os("XDG_CACHE_HOME").map(PathBuf::from);
    let cache = cache.or_else(|| Some(env::home_dir()?.join(".cache")))?;
    let name = format!("{:x}.png", md5::compute(formats::uri(path.to_str()?)));
    let sizes = [
        ("normal", 128),
        ("large", 256),
        ("x-large", 512),
        ("xx-large", 1024),
    ];
    let enough = sizes.iter().filter(|(_, size)| *size >= side);
    let smaller = sizes.iter().rev().filter(|(_, size)| *size < side);
    enough
        .chain(smaller)
        .map(|(size, _)| cache.join("thumbnails").join(size).join(&name))
        .find(|made| made.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use oriel_draw::Pixmap;

    #[test]
    fn pictures_come_from_a_thread_that_can_start_again() {
        let folder = env::temp_dir().join(format!("oriel-pictures-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("red.png");
        let red = Pixmap::from_pixels(40, 20, vec![0xFFFF_0000; 800]);
        fs::write(&path, red.to_png()).unwrap();
        let text = folder.join("text.txt");
        fs::write(&text, "words").unwrap();
        let (send, receive) = channel();
        let proxy = Proxy::new(move |message| drop(send.send(message)));
        let mut pictures = Pictures::default();
        for restart in [false, true] {
            if restart {
                // The other end is gone.
                pictures.requests = Some(channel().0);
            }
            for (path, there) in [(&path, true), (&text, false)] {
                pictures.ask(path.to_str().unwrap(), 10, proxy.clone());
                let message = receive.recv_timeout(Duration::from_secs(20));
                let Ok(Message::FilePicture { picture, .. }) = message else {
                    panic!("{message:?}");
                };
                assert_eq!(picture.is_some(), there);
                if let Some(picture) = picture {
                    assert_eq!(picture.pixels().width(), 10);
                }
            }
        }
        fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn file_managers_name_their_pictures_after_the_link() {
        // The example of the specification.
        let name = md5::compute("file:///home/jens/photos/me.png");
        assert_eq!(format!("{name:x}"), "c6ee772d9e49320e97ec29a7eb5b1697");
    }
}
