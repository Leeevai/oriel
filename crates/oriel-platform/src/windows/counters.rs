//! Counters that Windows keeps of itself.

use windows::{
    Win32::System::Performance::{
        PDH_HCOUNTER, PDH_HQUERY, PdhAddEnglishCounterW, PdhCollectQueryData, PdhOpenQueryW,
    },
    core::{Owned, PCWSTR},
};

/// Counters that are read together.
pub(super) struct Counters<const N: usize> {
    query: Owned<PDH_HQUERY>,
    /// In the order of their names.
    pub all: [PDH_HCOUNTER; N],
}

impl<const N: usize> Counters<N> {
    /// Finds counters by their English names, which work in every language.
    pub fn open(names: [PCWSTR; N]) -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        if unsafe { PdhOpenQueryW(None, 0, &mut query) } != 0 {
            return None;
        }
        let query = unsafe { Owned::new(query) };
        let mut all = [PDH_HCOUNTER::default(); N];
        for (name, counter) in names.into_iter().zip(&mut all) {
            if unsafe { PdhAddEnglishCounterW(*query, name, 0, counter) } != 0 {
                return None;
            }
        }
        Some(Self { query, all })
    }

    /// Brings all of them up to date.
    pub fn collect(&self) -> bool {
        unsafe { PdhCollectQueryData(*self.query) == 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;

    #[test]
    fn only_counters_that_exist_are_found() {
        let real = Counters::open([w!("\\System\\Processes")]).unwrap();
        assert!(real.collect());
        assert!(Counters::open([w!("\\Oriel\\Cookies")]).is_none());
    }
}
