//! The `manifest_diagnostic` relation of the language: one row for each `Cargo.toml` Cargo's reading refused, with what it said.

use super::constants::{
    CARGO_MANIFEST, FILE_ORIGIN, INCONSISTENT_WORKSPACE, PARSE, UNREADABLE_MANIFEST, VALIDATION,
};
use crate::domain::links::types::ProjectRows;
use crate::domain::manifests::interface::RowReaders;
use crate::domain::packages::interface::Packages as _;

use crate::domain::packages::types::{Diagnosed, Stage};

/// The reader the `ryo_language::reads!` below binds the `manifest_diagnostic` relation's rows to.
pub(crate) struct ManifestDiagnosticItem<R>(pub(crate) core::marker::PhantomData<R>);

// The reader says a refusal as text, with no place in it a byte span could be made of, so the row is at the origin of the file; a
// manifest the run does not list has no file to say it of.
ryo_language::reads! {
    ManifestDiagnosticItem<R: RowReaders> => ryo_language::ManifestDiagnostic, manifests(ProjectRows<R>) |input, symbols|
    model diagnosed: Vec<Diagnosed> = (input.derived.facts.located.as_ref().map(|located| input.derived.readers.packages().diagnoses_in(input.request.files, &located.packages))) {
        given packages = input.derived.readers.packages();
        each (diagnosed) as diagnosis {
            row {
                file: value(diagnosis.file),
                span: value(ryo_language::ByteSpan { start: ryo_language::Offset::from(0), end: ryo_language::Offset::from(0) }),
                location_kind: value(packages.named(symbols, ryo_language::NameText::from(FILE_ORIGIN))),
                phase: value(packages.named(symbols, ryo_language::NameText::from(match diagnosis.stage {
                    Stage::Parse => PARSE,
                    Stage::Validation => VALIDATION,
                }))),
                schema: value(packages.named(symbols, ryo_language::NameText::from(CARGO_MANIFEST))),
                code: value(packages.named(symbols, ryo_language::NameText::from(match diagnosis.stage {
                    Stage::Parse => UNREADABLE_MANIFEST,
                    Stage::Validation => INCONSISTENT_WORKSPACE,
                }))),
                message: value(packages.named(symbols, ryo_language::NameText::from(&*diagnosis.reason.0))),
            }
        }
    }
}
