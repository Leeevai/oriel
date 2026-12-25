//! Artwork, as players hand it out: a file with a picture.

use oriel_ui::Cover;
use std::sync::Arc;

/// The longest side that artwork is kept at, in pixels.
const SIDE: usize = 512;

/// Makes a cover of artwork, which is not needed any more after that. With `trace`, it
/// says so when there is no picture in it.
pub(crate) fn read(bytes: &[u8], trace: bool) -> Option<Arc<Cover>> {
    let cover = Cover::new(bytes, SIDE).map(Arc::new);
    if trace && cover.is_none() {
        eprintln!("oriel: {} bytes of artwork are no picture", bytes.len());
    }
    cover
}
