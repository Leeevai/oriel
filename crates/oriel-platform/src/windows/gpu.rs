//! How busy the graphics processors are, by the counters of the system.

use super::screens;
use oriel_core::stats::GpuSample;
use std::{cell::RefCell, cmp::Reverse, collections::BTreeMap};
use windows::{
    Wdk::Graphics::Direct3D::{
        D3DKMT_ADAPTERREGISTRYINFO, D3DKMT_CLOSEADAPTER, D3DKMT_OPENADAPTERFROMLUID,
        D3DKMT_QUERYADAPTERINFO, D3DKMTCloseAdapter, D3DKMTOpenAdapterFromLuid,
        D3DKMTQueryAdapterInfo, KMTQAITYPE_ADAPTERREGISTRYINFO,
    },
    Win32::{
        Foundation::LUID,
        System::Performance::{
            PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
            PdhAddEnglishCounterW, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
            PdhOpenQueryW,
        },
    },
    core::{Owned, PCWSTR, w},
};

/// There is one of these for each program and each engine that it uses.
const COUNTERS: PCWSTR = w!("\\GPU Engine(*)\\Utilization Percentage");

thread_local! {
    /// Kept between readings: the system counts from one to the next.
    static QUERY: RefCell<Option<Query>> = const { RefCell::new(None) };
}

/// Reads all processors, the busiest first.
pub(crate) fn read() -> Vec<GpuSample> {
    QUERY.with_borrow_mut(|query| {
        if query.is_none() {
            *query = Query::open();
        }
        query.as_mut().map(Query::read).unwrap_or_default()
    })
}

struct Query {
    query: Owned<PDH_HQUERY>,
    counters: PDH_HCOUNTER,
    names: BTreeMap<u64, String>,
}

impl Query {
    fn open() -> Option<Self> {
        let (mut query, mut counters) = (PDH_HQUERY::default(), PDH_HCOUNTER::default());
        unsafe {
            if PdhOpenQueryW(None, 0, &mut query) != 0 {
                return None;
            }
            let query = Owned::new(query);
            let added = PdhAddEnglishCounterW(*query, COUNTERS, 0, &mut counters) == 0;
            added.then(|| Self {
                query,
                counters,
                names: BTreeMap::new(),
            })
        }
    }

    fn read(&mut self) -> Vec<GpuSample> {
        let busy = utilization(self.engines());
        busy.into_iter()
            .map(|(processor, percent)| GpuSample {
                name: self
                    .names
                    .entry(processor)
                    .or_insert_with(|| name(processor))
                    .clone(),
                utilization: Some(percent),
                memory_used: None,
                memory_total: None,
            })
            .collect()
    }

    /// For how much of the time since the last reading each program had an engine.
    fn engines(&self) -> Vec<(String, f64)> {
        let (mut size, mut count) = (0, 0);
        unsafe {
            if PdhCollectQueryData(*self.query) != 0 {
                return Vec::new();
            }
            // This fails, but it says how much room there has to be. The names are
            // behind the numbers.
            PdhGetFormattedCounterArrayW(
                self.counters,
                PDH_FMT_DOUBLE,
                &mut size,
                &mut count,
                None,
            );
            let room = (size as usize).div_ceil(size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>());
            let mut items = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); room];
            let read = PdhGetFormattedCounterArrayW(
                self.counters,
                PDH_FMT_DOUBLE,
                &mut size,
                &mut count,
                Some(items.as_mut_ptr()),
            );
            if room == 0 || read != 0 {
                return Vec::new();
            }
            items[..count as usize]
                .iter()
                .filter(|item| item.FmtValue.CStatus == 0)
                .map(|item| {
                    let name = String::from_utf16_lossy(item.szName.as_wide());
                    (name, item.FmtValue.Anonymous.doubleValue)
                })
                .collect()
        }
    }
}

/// The share of each processor that is in use, the highest first. A processor has
/// engines for different things, and is as busy as the busiest of them.
fn utilization(engines: Vec<(String, f64)>) -> Vec<(u64, f32)> {
    let mut busy: BTreeMap<u64, BTreeMap<String, f64>> = BTreeMap::new();
    for (name, percent) in engines {
        if let Some((processor, engine)) = parts(&name) {
            let engines = busy.entry(processor).or_default();
            *engines.entry(engine.to_owned()).or_default() += percent;
        }
    }
    let mut all: Vec<(u64, f32)> = busy
        .into_iter()
        .map(|(processor, engines)| {
            let most = engines.into_values().fold(0.0, f64::max);
            (processor, most.min(100.0) as f32)
        })
        .collect();
    // While none has much to do, their order should not change all the time.
    all.sort_by_key(|(_, percent)| Reverse(percent.round() as u32));
    all
}

/// The processor and the engine that a name is about, such as
/// `pid_4_luid_0x00000000_0x0000CA1F_phys_0_eng_3_engtype_Copy`.
fn parts(name: &str) -> Option<(u64, &str)> {
    let (_, name) = name.split_once("_luid_")?;
    let mut parts = name.splitn(3, '_');
    let mut number = || u64::from_str_radix(parts.next()?.strip_prefix("0x")?, 16).ok();
    let processor = number()? << 32 | number()?;
    Some((processor, parts.next()?))
}

/// What a processor is called.
fn name(processor: u64) -> String {
    let mut opened = D3DKMT_OPENADAPTERFROMLUID {
        AdapterLuid: LUID {
            LowPart: processor as u32,
            HighPart: (processor >> 32) as i32,
        },
        hAdapter: 0,
    };
    let mut about = D3DKMT_ADAPTERREGISTRYINFO::default();
    unsafe {
        if D3DKMTOpenAdapterFromLuid(&mut opened).is_err() {
            return String::new();
        }
        let mut question = D3DKMT_QUERYADAPTERINFO {
            hAdapter: opened.hAdapter,
            Type: KMTQAITYPE_ADAPTERREGISTRYINFO,
            pPrivateDriverData: (&raw mut about).cast(),
            PrivateDriverDataSize: size_of::<D3DKMT_ADAPTERREGISTRYINFO>() as u32,
        };
        // Without an answer, the name stays empty.
        let _ = D3DKMTQueryAdapterInfo(&mut question);
        let _ = D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER {
            hAdapter: opened.hAdapter,
        });
    }
    screens::text(&about.AdapterString)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_processor_is_as_busy_as_its_busiest_engine() {
        let engines = [
            (
                "pid_4_luid_0x00000000_0x0000CA1F_phys_0_eng_0_engtype_3D",
                30.0,
            ),
            (
                "pid_8_luid_0x00000000_0x0000CA1F_phys_0_eng_0_engtype_3D",
                12.0,
            ),
            (
                "pid_8_luid_0x00000000_0x0000CA1F_phys_0_eng_1_engtype_Copy",
                40.0,
            ),
            (
                "pid_8_luid_0x00000001_0x00000002_phys_0_eng_0_engtype_3D",
                101.5,
            ),
            (
                "pid_8_luid_0x00000000_0x00000003_phys_0_eng_0_engtype_3D",
                0.4,
            ),
            ("something else", 90.0),
        ];
        let engines = engines.map(|(name, percent)| (name.to_owned(), percent));
        assert_eq!(
            utilization(engines.to_vec()),
            [(0x1_0000_0002, 100.0), (0xCA1F, 42.0), (3, 0.4)]
        );
    }

    #[test]
    fn a_processor_that_is_gone_has_no_name() {
        assert_eq!(name(u64::MAX), "");
    }
}
