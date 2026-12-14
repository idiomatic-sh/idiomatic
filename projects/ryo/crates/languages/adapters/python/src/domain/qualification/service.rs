//! Classify Python builtin provenance and emit the versioned names of the builtin catalog.
use super::constants::{ADDED_BUILTINS, BUILTIN_NAMES, PYTHON_THREE};
use super::interface::{BuiltinRows, Qualification};
use super::types::{Builtin, Version};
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

/// The worker's measured projection of the qualification vocabulary.
#[derive(Clone)]
pub(super) struct BuiltinWriterService<I, P> {
    /// Recorder selected at worker construction.
    instruments: I,
    /// Vocabulary used for each entry.
    vocabulary: P,
}

impl<I: ryo_language::Instruments, P> BuiltinWriterService<I, P> {
    /// Bind the selected collaborators and recorder for this worker.
    pub(super) const fn new(instruments: I, vocabulary: P) -> Self {
        Self {
            instruments,
            vocabulary,
        }
    }
}

impl<I: ryo_language::Instruments, P: Qualification> super::interface::BuiltinWriterServicePort
    for BuiltinWriterService<I, P>
{
    fn builtin_rows(&self, rows: &mut impl BuiltinRows) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(BuiltinWriter.builtin_rows)
            )));
        for name in BUILTIN_NAMES {
            if let Some(since) = self.vocabulary.builtin_named(*name) {
                rows.write(Builtin { name: *name, since });
            }
        }

        self.instruments.leave(mark, &[]);
    }
}
