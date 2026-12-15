//! `query`'s `corpus` provider variant benchmark comparing `ignore` and `memory`.

use crate::outbound::corpus::memory::InnerOff;
use ryo_language::{FilePath, GivenProjectInventory, RootPath};
use ryo_query::outbound::corpus::factory::{ignore, memory};
use ryo_query::outbound::corpus::interface::CorpusOutboundPort as _;
use ryo_query::outbound::corpus::types::{
    CorpusEntry, CorpusFile, CorpusInput, CorpusInventory, CorpusListing, FileExecutable,
    OwnedCorpusEntry, OwnedFileBytes, SkippedDirectories,
};

/// Number of files materialized for each variant run.
const FILES: usize = 32;

/// Every corpus adapter built by `corpus::factory`.
#[derive(Clone, Copy, Debug)]
enum Variant {
    /// Disk-walking ignore adapter.
    Ignore,
    /// In-memory corpus adapter.
    Memory,
}

impl Variant {
    /// Every adapter variant measured back to back.
    const ALL: [Self; 2] = [Self::Ignore, Self::Memory];
}

/// Builds `FILES` small synthetic corpus files.
fn sample_files() -> Vec<CorpusFile> {
    (0..FILES)
        .map(|ix| CorpusFile {
            path: FilePath::from(format!("pkg/mod_{ix}.py")),
            bytes: OwnedFileBytes::from(format!("def f_{ix}(): return {ix}\n").into_bytes()),
            executable: FileExecutable::PosixNotExecutable,
        })
        .collect()
}

/// Reads every listed entry from `adapter` and returns total byte count.
fn sum_inventory<C>(adapter: &C, inv: CorpusInventory) -> usize
where
    C: ryo_query::outbound::corpus::interface::CorpusOutboundPort,
{
    match inv {
        CorpusInventory::Walked(entries) => entries
            .into_iter()
            .filter_map(|item| match item {
                CorpusInput::Available(OwnedCorpusEntry::Stamped(entry)) => Some(entry.path),
                CorpusInput::Available(OwnedCorpusEntry::Listed(path)) => Some(path),
                CorpusInput::ReadFailed { .. } | CorpusInput::Unreadable { .. } => None,
            })
            .map(|path| {
                adapter
                    .read(CorpusEntry::Listed(&path))
                    .map_or(0, |ver| ver.bytes.as_ref().len())
            })
            .sum(),
        CorpusInventory::Listed { paths, .. } => paths
            .as_ref()
            .iter()
            .map(|path| {
                adapter
                    .read(CorpusEntry::Listed(path))
                    .map_or(0, |ver| ver.bytes.as_ref().len())
            })
            .sum(),
    }
}

/// Lists every file and reads its bytes through each `corpus` adapter variant.
#[divan::bench(args = Variant::ALL)]
fn inventory_and_read(bencher: divan::Bencher<'_, '_>, variant: Variant) {
    let files = sample_files();
    let dir = tempfile::tempdir().expect("temp corpus dir created");
    for file in &files {
        let full = dir.path().join(file.path.as_ref());
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).expect("parent dir created");
        }
        std::fs::write(&full, file.bytes.as_ref()).expect("corpus file written");
    }
    match variant {
        Variant::Ignore => {
            let adapter = ignore(
                RootPath::from(dir.path().to_string_lossy().into_owned()),
                Vec::new(),
                SkippedDirectories::default(),
                InnerOff,
            );
            bencher.bench_local(|| {
                let inv = adapter
                    .inventory(CorpusListing::Walked)
                    .expect("inventory listed");
                sum_inventory(&adapter, inv)
            });
        }
        Variant::Memory => {
            let adapter = memory(files, GivenProjectInventory::default(), InnerOff);
            bencher.bench_local(|| {
                let inv = adapter
                    .inventory(CorpusListing::Walked)
                    .expect("inventory listed");
                sum_inventory(&adapter, inv)
            });
        }
    }
}
