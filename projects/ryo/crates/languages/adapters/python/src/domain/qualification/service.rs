//! Classify Python builtin provenance and emit the versioned names of the builtin catalog.
use super::constants::{ADDED_BUILTINS, BUILTIN_NAMES, PYTHON_THREE};
use super::interface::{BuiltinNames, Qualification};
use super::types::Version;
use ryo_language::NameText;

/// Whether `name` is one of `BUILTIN_NAMES`, using binary search over the sorted catalog.
fn is_builtin(name: NameText<'_>) -> ryo_language::Flag {
    let target = <&str>::from(name);
    if BUILTIN_NAMES
        .binary_search_by(|entry| <&str>::from(*entry).cmp(target))
        .is_ok()
    {
        ryo_language::Flag::Raised
    } else {
        ryo_language::Flag::Lowered
    }
}

/// The `qualification` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct QualificationService;

impl Qualification for QualificationService {
    fn builtin_named(&self, name: NameText<'_>) -> Option<Version> {
        if is_builtin(name) == ryo_language::Flag::Lowered {
            return None;
        }
        let version = ADDED_BUILTINS
            .iter()
            .find(|entry| entry.name == name)
            .map_or(PYTHON_THREE, |entry| entry.since);
        Some(version)
    }
}

impl<S: Qualification, N, I> Qualification for super::types::BuiltinWriter<S, N, I> {
    fn builtin_named(&self, name: NameText<'_>) -> Option<Version> {
        self.qualification.builtin_named(name)
    }
}

impl<S: Qualification, N: BuiltinNames, I: ryo_language::Instruments>
    super::interface::WriteQualification for super::types::BuiltinWriter<S, N, I>
{
    type Names = N;
    fn builtin_rows(
        &self,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        held: &mut N::Cache,
        mut emit: impl FnMut(ryo_language::Symbol, Version),
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(BuiltinWriter.builtin_rows)
            )));
        for name in BUILTIN_NAMES {
            if let Some(since) = self.builtin_named(*name) {
                emit(self.names.builtin_word(words, held, *name), since);
            }
        }

        self.instruments.leave(mark, &[]);
    }
}
