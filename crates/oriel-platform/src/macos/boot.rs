//! Which start of the computer this is.

use std::{ffi::CStr, ptr};

/// Names for it. The first one stays until the Mac restarts. The other is what earlier
/// versions of Oriel used: the second of the start, which changes when the clock is set
/// right.
pub(crate) fn names() -> Vec<String> {
    let time = sysinfo::System::boot_time().ok();
    let time = time.map(|time| time.to_string());
    session().into_iter().chain(time).collect()
}

/// What the kernel calls this start.
fn session() -> Option<String> {
    let mut name = [0_u8; 64];
    let mut length = name.len();
    let failed = unsafe {
        libc::sysctlbyname(
            c"kern.bootsessionuuid".as_ptr(),
            name.as_mut_ptr().cast(),
            &raw mut length,
            ptr::null_mut(),
            0,
        )
    };
    let name = CStr::from_bytes_until_nul(&name).ok()?.to_str().ok()?;
    (failed == 0 && !name.is_empty()).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_has_a_name_that_is_no_time() {
        let names = names();
        assert_eq!(names.len(), 2);
        assert_eq!(names[0].len(), 36, "{names:?}");
        assert_eq!(session().as_ref(), names.first());
    }
}
