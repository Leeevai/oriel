//! How much the drives read and write, by the counters of the system.

use super::counters::Counters;
use oriel_core::stats::Flow;
use std::cell::RefCell;
use windows::{
    Win32::System::Performance::{PDH_CSTATUS_NEW_DATA, PDH_RAW_COUNTER, PdhGetRawCounterValue},
    core::{PCWSTR, w},
};

const NAMES: [PCWSTR; 2] = [
    w!("\\PhysicalDisk(_Total)\\Disk Read Bytes/sec"),
    w!("\\PhysicalDisk(_Total)\\Disk Write Bytes/sec"),
];

thread_local! {
    /// To open them takes much longer than to read them.
    static COUNTERS: RefCell<Option<Counters<2>>> = const { RefCell::new(None) };
}

/// What all drives have read and written since the computer was started.
pub(crate) fn total() -> Option<Flow> {
    COUNTERS.with_borrow_mut(|counters| {
        if counters.is_none() {
            *counters = Counters::open(NAMES);
        }
        let counters = counters.as_ref().filter(|counters| counters.collect())?;
        // Their names speak of seconds, but underneath they count bytes.
        let [incoming, outgoing] = counters.all.map(|counter| {
            let mut value = PDH_RAW_COUNTER::default();
            let read = unsafe { PdhGetRawCounterValue(counter, None, &mut value) };
            (read == 0 && value.CStatus <= PDH_CSTATUS_NEW_DATA).then_some(value.FirstValue as f64)
        });
        Some(Flow {
            incoming: incoming?,
            outgoing: outgoing?,
        })
    })
}
