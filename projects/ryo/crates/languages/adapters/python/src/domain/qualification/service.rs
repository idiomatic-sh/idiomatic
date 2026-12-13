//! Classify Python builtin provenance and emit the versioned names of the builtin catalog.
use super::constants::{ADDED_BUILTINS, BUILTIN_NAMES, PYTHON_THREE};
use super::interface::{BuiltinCatalog, BuiltinNames};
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

impl BuiltinCatalog for super::types::BuiltinInventory {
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

/// Projects a catalog through the worker's selected dictionary policy.
#[derive(Clone, Debug)]
pub(crate) struct QualificationService<S, N, I> {
    /// Catalog shared with file interning.
    qualification: S,
    /// Dictionary policy for projected names.
    names: N,
    /// Provider's recorder.
    instruments: I,
}
impl<S: BuiltinCatalog, N: BuiltinNames, I: ryo_language::Instruments>
    QualificationService<S, N, I>
{
    /// Select a catalog, dictionary and recording kit together.
    #[must_use = "returns the bound builtin projection"]
    pub(crate) const fn new(qualification: S, names: N, instruments: I) -> Self {
        Self {
            qualification,
            names,
            instruments,
        }
    }
}
impl<S: BuiltinCatalog, N, I> BuiltinCatalog for QualificationService<S, N, I> {
    fn builtin_named(&self, name: NameText<'_>) -> Option<Version> {
        self.qualification.builtin_named(name)
    }
}

impl<S: BuiltinCatalog, N: BuiltinNames, I: ryo_language::Instruments>
    super::interface::Qualification for QualificationService<S, N, I>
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
