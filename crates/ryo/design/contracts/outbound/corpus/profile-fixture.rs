// Joined-build fixture. The evidence runner supplies one composition per diagnostic process.
use ryo_corpus::outbound::corpus::{factory, interface::CorpusPort};
use ryo_corpus::{CorpusEntry, CorpusListing, PathStat, SkippedDirectories};
use ryo_language::{FilePath, GivenProjectInventory, RootPath};
use instrumentation::Instruments;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// Exercise the same public operations in every diagnostic composition.
pub fn exercise(kit: impl Instruments, base: &Path, selected: &str, repeats: usize) {
    let path = |text: &str| FilePath::from(text.to_owned());
    let root = |p: &Path| RootPath::from(p.to_str().unwrap().to_owned());
    let disk = |p: &Path| factory::ignore(root(p), vec![], SkippedDirectories(vec![]), kit.clone());
    let live = disk(base);
    let file = path("file");
    let missing = path("absent");
    let bad = disk(&base.join("file"));
    let absent = disk(&base.join("absent"));
    let given = factory::memory(vec![], GivenProjectInventory::default(), kit.clone());
    let run = |name: &str| selected == "all" || selected == name;
    for _ in 0..repeats {
        if run("inventory.walk") {
            assert!(live.inventory(CorpusListing::Walked).is_ok());
        }
        if run("inventory") {
            assert!(live.inventory(CorpusListing::Listed(vec![file.clone()].into())).is_ok());
            assert!(bad.inventory(CorpusListing::Walked).is_err());
        }
        if run("read") {
            assert!(live.read(CorpusEntry::Listed(&file)).is_ok());
            assert!(live.read(CorpusEntry::Listed(&missing)).is_err());
            assert!(live.read(CorpusEntry::Listed(&path("dir"))).is_err());
            let Ok(PathStat::Found(mut stale)) = live.stat(&file) else { panic!("fixture file missing") };
            stale.stamp.size = u64::MAX.into();
            assert!(live.read(CorpusEntry::Stamped(&stale)).is_err());
        }
        if run("root") {
            std::hint::black_box((live.root(), bad.root(), absent.root()));
        }
        if run("stat") {
            for name in ["file", "dir", "absent", "file/child"] {
                drop(std::hint::black_box(live.stat(&path(name))));
            }
        }
        if run("observe_entry") {
            for name in ["file", "dir", "fifo", "absent"] {
                std::hint::black_box(live.observe_entry(Path::new(name)));
            }
            let native = Path::new(std::ffi::OsStr::from_bytes(&[0xff]));
            std::hint::black_box(given.observe_entry(native));
        }
        if run("observed") {
            live.observed(|key, state| { std::hint::black_box((key, state)); });
            given.observed(|key, state| { std::hint::black_box((key, state)); });
        }
        if run("missing_contribution") {
            assert_eq!(given.missing_contribution(&root(base), &file).as_ref(), "cannot read the file");
            assert_ne!(given.missing_contribution(&root(base), &missing).as_ref(), "cannot read the file");
        }
    }
}
