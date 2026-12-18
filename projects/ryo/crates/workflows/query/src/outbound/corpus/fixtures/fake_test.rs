//! Runs the shared `CorpusOutboundPort` contract and error-variant proofs against [`CorpusFake`].
use super::super::super::errors::CorpusError;
use super::super::super::interface::CorpusOutboundPort as _;
use super::super::super::types::{
    ClosedInventory, FileObservation, FileSize, PathList, ProjectAuthorityInputs, ReadFailure,
    RepositorySource, RootState,
};
use super::CorpusFake;
use ryo_language::author::types::{FilePath, ObservedEntryState};
use std::path::PathBuf;

#[test]
fn passes_contract() {
    crate::outbound::corpus::fixtures::contract::check(&CorpusFake::contract_fixture());
}

#[test]
fn fake_supports_custom_root_state_and_all_error_variants_format() {
    let fake = CorpusFake::from_files(Vec::new()).with_root_state(RootState::NotADirectory);
    assert_eq!(fake.root(), RootState::NotADirectory);

    let observation = FileObservation {
        path: PathBuf::from("src/lib.rs"),
        state: ObservedEntryState::File,
    };
    assert_eq!(observation.state, ObservedEntryState::File);

    let authority_inputs = [
        ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        ProjectAuthorityInputs {
            repository: RepositorySource::Given,
            inventory: ClosedInventory::Listed(PathList::from(vec![FilePath::from(String::from(
                "src/lib.rs",
            ))])),
        },
        ProjectAuthorityInputs {
            repository: RepositorySource::Disk(PathBuf::from("/tmp")),
            inventory: ClosedInventory::FromCorpus,
        },
    ];
    assert_eq!(authority_inputs.len(), 3_usize);

    let sample_path = FilePath::from(String::from("src/lib.rs"));
    let all_errors = [
        CorpusError::Missing {
            path: sample_path.clone(),
            reason: ReadFailure::from(String::from("not found")),
        },
        CorpusError::Unreadable {
            path: sample_path.clone(),
            reason: ReadFailure::from(String::from("permission denied")),
        },
        CorpusError::Unstable {
            path: sample_path.clone(),
        },
        CorpusError::TooLarge {
            path: sample_path,
            size: FileSize::from(5_000_000_000_u64),
        },
    ];
    for error in all_errors {
        let rendered = error.to_string();
        match error {
            CorpusError::Missing { .. } => assert!(rendered.contains("cannot read `src/lib.rs`")),
            CorpusError::Unreadable { .. } => {
                assert!(rendered.contains("cannot read `src/lib.rs`: permission denied"));
            }
            CorpusError::Unstable { .. } => {
                assert!(rendered.contains("`src/lib.rs` changed while it was read"));
            }
            CorpusError::TooLarge { .. } => {
                assert!(rendered.contains("5000000000 bytes"));
            }
        }
    }
}
