//! The registry in which the parts of a Mac say what they are, and what they do.

use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString, CFType, ConcreteType};
use objc2_io_kit::{
    IOIteratorNext, IOObjectRelease, IORegistryEntryCreateCFProperty, IOServiceGetMatchingServices,
    IOServiceMatching, io_object_t, kIOMainPortDefault,
};
use std::ffi::CStr;

/// A part of the computer.
pub(crate) struct Part(io_object_t);

impl Drop for Part {
    fn drop(&mut self) {
        IOObjectRelease(self.0);
    }
}

/// Finds all parts of a kind.
pub(crate) fn parts(kind: &CStr) -> Vec<Part> {
    let kind = unsafe { IOServiceMatching(kind.as_ptr()) };
    let kind = kind.map(|kind| unsafe { CFRetained::cast_unchecked::<CFDictionary>(kind) });
    let mut all = 0;
    if unsafe { IOServiceGetMatchingServices(kIOMainPortDefault, kind, &raw mut all) } != 0 {
        return Vec::new();
    }
    let all = Part(all);
    let next = || Some(IOIteratorNext(all.0)).filter(|part| *part != 0);
    std::iter::from_fn(next).map(Part).collect()
}

impl Part {
    pub fn text(&self, name: &'static str) -> Option<String> {
        self.property::<CFString>(name).map(|text| text.to_string())
    }

    pub fn numbers(&self, name: &'static str) -> Option<Numbers> {
        let numbers: CFRetained<CFDictionary> = self.property(name)?;
        // The names of all properties are strings.
        Some(Numbers(unsafe { CFRetained::cast_unchecked(numbers) }))
    }

    fn property<T: ConcreteType>(&self, name: &'static str) -> Option<CFRetained<T>> {
        let name = CFString::from_static_str(name);
        let value = unsafe { IORegistryEntryCreateCFProperty(self.0, Some(&name), None, 0) };
        value?.downcast().ok()
    }
}

/// Several numbers with names.
pub(crate) struct Numbers(CFRetained<CFDictionary<CFString, CFType>>);

impl Numbers {
    pub fn get(&self, name: &'static str) -> Option<f64> {
        let value = self.0.get(&CFString::from_static_str(name))?;
        value.downcast_ref::<CFNumber>()?.as_f64()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mac_has_drives_and_they_say_what_they_did() {
        let drives = parts(c"IOBlockStorageDriver");
        let numbers = drives.iter().find_map(|drive| drive.numbers("Statistics"));
        let numbers = numbers.expect("it was started from one");
        assert!(numbers.get("Bytes (Read)") > Some(0.0));
        assert_eq!(numbers.get("Cookies"), None);
        assert!(drives[0].text("Statistics").is_none(), "that is no text");
        assert!(parts(c"OrielHasNoSuchPart").is_empty());
    }
}
