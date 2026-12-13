//! The `manifest_diagnostic` relation of the language: one row for each manifest the reader refused, and for each `catalog:` requirement
//! no catalog has an entry for, with what was said.

use super::constants::{
    FILE_ORIGIN, PARSE, UNREADABLE_MANIFEST, UNRESOLVED_CATALOG_ENTRY, VALIDATION,
};
use crate::domain::manifests::interface::{ProjectRows, RowReaders};
use crate::domain::packages::interface::{ManifestSymbols as _, Packages as _};
use crate::domain::packages::types::{Diagnosed, Stage};
use ryo_language::{ByteSpan, NameText, Offset};

/// Answers the `manifest-diagnostic` rows of the repository's manifests.
pub(crate) struct ManifestDiagnosticItem<R>(pub(crate) core::marker::PhantomData<fn() -> R>);

// The reader says a refusal as text, with no place in it a byte span could be made of, so the row is at the origin of the file.
ryo_language::reads! {
    ManifestDiagnosticItem<R: RowReaders> => ryo_language::ManifestDiagnostic, manifests(ProjectRows<R>) |input, symbols|
    model diagnosed: Vec<Diagnosed> = (Some(input.derived.readers.packages().diagnoses_in(input.request.files, &input.derived.linked.packages))) {
        each (diagnosed) as diagnosis {
            row {
                file: value(diagnosis.file),
                span: value(ByteSpan { start: Offset::from(0), end: Offset::from(0) }),
                location_kind: value(input.derived.readers.symbols().intern(symbols, NameText::from(FILE_ORIGIN))),
                phase: value(input.derived.readers.symbols().intern(symbols, NameText::from(match diagnosis.stage {
                    Stage::Parse => PARSE,
                    Stage::Validation => VALIDATION,
                }))),
                schema: value(input.derived.readers.symbols().intern(symbols, NameText::from(diagnosis.read_as.0.as_ref()))),
                code: value(input.derived.readers.symbols().intern(symbols, NameText::from(match diagnosis.stage {
                    Stage::Parse => UNREADABLE_MANIFEST,
                    Stage::Validation => UNRESOLVED_CATALOG_ENTRY,
                }))),
                message: value(input.derived.readers.symbols().intern(symbols, NameText::from(diagnosis.reason.as_ref()))),
            }
        }
    }
}
