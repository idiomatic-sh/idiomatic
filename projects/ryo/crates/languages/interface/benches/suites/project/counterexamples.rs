//! Counterexample helpers and path extraction for the `project` benchmark suite.

use super::{
    AppendReplay, CandidateReplay, Counterexample, DeliveryReplay, EntriesReplay, FileId, FilePath,
    FixtureFile, ProjectObserved, ProjectReplay, ReplayError,
};

impl Counterexample<ProjectReplay> for ProjectObserved {
    fn change(&mut self) -> Result<(), ReplayError> {
        Counterexample::<ProjectReplay>::change(&mut self.workspace_rows)
    }
}

impl Counterexample<DeliveryReplay> for FileId {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = Self::from(u32::from(*self) ^ 1);
        Ok(())
    }
}

/// Challenge each entry-list verifier without changing its path count.
macro_rules! challenge_path {
    ($(@const $flag:ident: bool,)? $owner:ty) => {
        impl$(<const $flag: bool>)? ryo_replay::Counterexample<$owner> for FilePath {
            fn change(&mut self) -> Result<(), ReplayError> {
                let mut path = self.as_ref().to_owned();
                ryo_replay::Counterexample::<$owner>::change(&mut path)?;
                *self = Self::from(path);
                Ok(())
            }
        }
    };
}

challenge_path!(EntriesReplay);
challenge_path!(@const DEMAND: bool, CandidateReplay<DEMAND>);
challenge_path!(AppendReplay);

/// Preserve the capture's source ordering for the manifest request.
pub(super) fn source_paths(files: Vec<FixtureFile>) -> Vec<FilePath> {
    files
        .into_iter()
        .map(|file| FilePath::from(file.path))
        .collect()
}
