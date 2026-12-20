//! Behavioral proofs for [`super::interface::SlotObserverHostServicePort`].

use super::factory as slot_observer_factory;
use super::interface::{SlotObserverServicePort, SlotObserverSessionServicePort as _};
use super::types::ScannedDigests;
use super::types::WorkerReadFailures;
use super::types::{ReadMeasurement, SlotProjectInit, SlotProjectPhase};
use crate::application::pipeline::types::{DiskAccess, ObservationCompleteness, SelectedCorpus};
use crate::domain::answer_codec::factory as answer_codec_factory;
use crate::domain::answer_codec::types::EncodedSlice;
use crate::outbound::corpus::adapters::memory::factory as memory_corpus;
use crate::outbound::corpus::fixtures::fake::CorpusFake;
use crate::outbound::corpus::types::{
    CorpusEntry, CorpusFile, FileExecutable, FileOrigin, FileSize, OwnedFileBytes, Stamp,
    StampedEntry,
};
use instrumentation::recording::Recorder;
use ryo_engine::source_read::interface::SourceReadServicePort as _;
use ryo_engine::source_read::types::ProjectSource;
use ryo_language::author::types::{
    FilePath, GivenProjectInventory, ObservedEntryState, ProjectInventoryCompleteness,
    ProjectSearchScope, RootPath, SourcePath,
};
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as _;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

fn check<H>(host: &H)
where
    H: SlotObserverServicePort,
{
    let root = RootPath::from(".".to_owned());
    assert_eq!(
        host.observe_entry(&root, Path::new("a.txt")),
        ObservedEntryState::File
    );
    assert_eq!(
        host.observe_entry(&root, Path::new("missing.txt")),
        ObservedEntryState::Missing
    );
    let digest = host.digest_bytes(EncodedSlice(b"hello"));
    assert_eq!(digest, host.digest_bytes(EncodedSlice(b"hello")));
    let entry = StampedEntry {
        path: FilePath::from("a.txt".to_owned()),
        stamp: Stamp {
            origin: FileOrigin::Given,
            size: FileSize::from(5_u64),
            executable: FileExecutable::PosixNotExecutable,
        },
    };
    assert_eq!(
        host.read_entry(
            &root,
            CorpusEntry::Stamped(&entry),
            ReadMeasurement::Unmeasured,
        )
        .expect("unmeasured read")
        .bytes
        .as_ref(),
        b"hello"
    );
    assert_eq!(
        host.read_entry(
            &root,
            CorpusEntry::Stamped(&entry),
            ReadMeasurement::Measured,
        )
        .expect("measured read")
        .bytes
        .as_ref(),
        b"hello"
    );

    let overlays = BTreeSet::from([FilePath::from("overlay.txt".to_owned())]);
    let given = GivenProjectInventory::default();
    let scope = ProjectSearchScope::Undeclared;
    let mut obs = H::Observer::from((
        host,
        SlotProjectInit {
            root: &root,
            overlay_paths: &overlays,
            given_inventory: &given,
            search_scope: &scope,
            disk_access: DiskAccess::Permitted,
            slot_files: &[],
        },
    ));
    obs.set_phase(SlotProjectPhase::Overlay);
    assert_eq!(
        obs.entry(Path::new("overlay.txt")),
        ObservedEntryState::File
    );
    obs.set_phase(SlotProjectPhase::Physical);
    obs.set_scanned_digests(ScannedDigests::default());
    obs.record_entry(Path::new("a.txt"), ObservedEntryState::File);
    obs.record_entry(Path::new("a.txt"), ObservedEntryState::Missing);
    let mut failures = WorkerReadFailures::default();
    let finished = obs.finish_entries(&mut failures);
    assert_eq!(
        finished.completeness,
        ObservationCompleteness::UnrecordableSeen
    );
    assert_eq!(
        obs.read_bytes(SourcePath::from("a.txt")),
        ProjectSource::Unavailable
    );
}

#[test]
fn passes_contract() {
    let rec = Recorder::default();
    let corpus = Arc::new(SelectedCorpus::<CorpusFake, _>::Memory(memory_corpus::new(
        vec![CorpusFile {
            executable: FileExecutable::PosixNotExecutable,
            path: FilePath::from("a.txt".to_owned()),
            bytes: OwnedFileBytes::from(b"hello".to_vec()),
        }],
        GivenProjectInventory {
            entries: Vec::new(),
            completeness: ProjectInventoryCompleteness::CompleteWithinDeclaredScope,
        },
        rec.clone(),
    )));
    let answer_codec = Arc::new(answer_codec_factory::new(rec.clone()));
    let host = slot_observer_factory::new(corpus, answer_codec, rec);
    let cloned = host.clone();
    check(&cloned);
}
