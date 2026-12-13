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
    type Writer<I: ryo_language::Instruments> = super::types::BuiltinWriter<Self, I>;

    fn writer<I>(&self, instruments: I) -> Self::Writer<I>
    where
        I: ryo_language::Instruments,
    {
        super::types::BuiltinWriter {
            qualification: *self,
            instruments,
        }
    }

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

impl<S: Qualification, I: ryo_language::Instruments> super::interface::WriteQualification
    for super::types::BuiltinWriter<S, I>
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
            if let Some(since) = self.qualification.builtin_named(*name) {
                rows.write(Builtin { name: *name, since });
            }
        }

        self.instruments.leave(mark, &[]);
    }
}
