//! The part of the registry that belongs to the person.

use super::screens;
use windows::{
    Win32::{
        Foundation::ERROR_FILE_NOT_FOUND,
        System::Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_READ, REG_OPTION_VOLATILE, REG_ROUTINE_FLAGS, REG_SZ,
            RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegCreateKeyExW,
            RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
        },
    },
    core::{HSTRING, Owned, PCWSTR, Result},
};

/// Makes a folder that the system forgets when the person logs off, unless it is
/// there already.
pub(crate) fn make_for_now(folder: PCWSTR) -> Result<()> {
    let mut key = HKEY::default();
    let forget = REG_OPTION_VOLATILE;
    unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            folder,
            None,
            None,
            forget,
            KEY_READ,
            None,
            &mut key,
            None,
        )
        .ok()?;
        drop(Owned::new(key));
    }
    Ok(())
}

/// Reads text.
pub(crate) fn text(folder: PCWSTR, name: PCWSTR) -> Option<String> {
    let bytes = value(folder, name, RRF_RT_REG_SZ)?;
    let (units, _) = bytes.as_chunks();
    let units: Vec<u16> = units.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
    Some(screens::text(&units))
}

/// Reads bytes.
pub(crate) fn bytes(folder: PCWSTR, name: PCWSTR) -> Option<Vec<u8>> {
    value(folder, name, RRF_RT_REG_BINARY)
}

/// Reads a number.
pub(crate) fn number(folder: PCWSTR, name: PCWSTR) -> Option<u32> {
    let bytes = value(folder, name, RRF_RT_REG_DWORD)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

fn value(folder: PCWSTR, name: PCWSTR, kind: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    let read = |to: Option<*mut u8>, length: &mut u32| {
        let to = to.map(|to| to.cast());
        let person = HKEY_CURRENT_USER;
        unsafe { RegGetValueW(person, folder, name, kind, None, to, Some(length)) }.ok()
    };
    let mut length = 0;
    read(None, &mut length).ok()?;
    let mut bytes = vec![0; length as usize];
    read(Some(bytes.as_mut_ptr()), &mut length).ok()?;
    bytes.truncate(length as usize);
    Some(bytes)
}

/// Writes text.
pub(crate) fn set_text(folder: PCWSTR, name: PCWSTR, text: &str) -> Result<()> {
    let text = HSTRING::from(text);
    // The zero at the end belongs to it.
    let length = (text.len() as u32 + 1) * 2;
    let from = Some(text.as_ptr().cast());
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, folder, name, REG_SZ.0, from, length) }.ok()
}

/// Removes something, if it is there.
pub(crate) fn remove(folder: PCWSTR, name: PCWSTR) -> Result<()> {
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, folder, name) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        done => done.ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::{Win32::System::Registry::RegDeleteTreeW, core::w};

    #[test]
    fn text_is_read_the_way_it_was_written() {
        let folder = w!("Software\\Oriel test");
        assert_eq!(text(folder, w!("Name")), None);
        make_for_now(folder).unwrap();
        for written in ["ñ🎵 two words", ""] {
            set_text(folder, w!("Name"), written).unwrap();
            assert_eq!(text(folder, w!("Name")).as_deref(), Some(written));
        }
        assert_eq!(bytes(folder, w!("Name")), None, "this is text");
        // What is there stays, unless it is removed.
        make_for_now(folder).unwrap();
        assert!(text(folder, w!("Name")).is_some());
        for _ in 0..2 {
            remove(folder, w!("Name")).unwrap();
            assert_eq!(text(folder, w!("Name")), None);
        }
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, folder) }
            .ok()
            .unwrap();
        remove(folder, w!("Name")).unwrap();
    }
}
