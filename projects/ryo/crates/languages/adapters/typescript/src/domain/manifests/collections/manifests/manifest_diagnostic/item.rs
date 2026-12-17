//! The `manifest_diagnostic` relation of the language: one row for each manifest the reader refused, and for each `catalog:` requirement
//! no catalog has an entry for, with what was said.

use super::constants::{
    FILE_ORIGIN, PARSE, UNREADABLE_MANIFEST, UNRESOLVED_CATALOG_ENTRY, VALIDATION,
};
use crate::domain::links::types::Linked;
use crate::domain::packages::types::PackageView;
use crate::domain::packages::types::{Diagnosed, Stage};
use ryo_language::ByteSpan;
use ryo_language::ManifestDiagnostic;
use ryo_language::NameText;
use ryo_language::Offset;

/// Answers the `manifest-diagnostic` rows of the repository's manifests.
pub(crate) struct ManifestDiagnosticItem;

// The reader says a refusal as text, with no place in it a byte span could be made of, so the row is at the origin of the file.
ryo_language::reads! {
    ManifestDiagnosticItem => ManifestDiagnostic, manifests(Linked) |input, symbols, _kit, worker|
    model diagnosed: Vec<Diagnosed> = (Some(Vec::<Diagnosed>::from(PackageView::from(input)))) {
        each (diagnosed) as diagnosis {
            row {
                file: value(diagnosis.file),
                span: value(ByteSpan { start: Offset::from(0), end: Offset::from(0) }),
                location_kind: value(worker.intern(symbols, NameText::from(FILE_ORIGIN))),
                phase: value(worker.intern(symbols, NameText::from(match diagnosis.stage {
                    Stage::Parse => PARSE,
                    Stage::Validation => VALIDATION,
                }))),
                schema: value(worker.intern(symbols, NameText::from(diagnosis.read_as.0.as_ref()))),
                code: value(worker.intern(symbols, NameText::from(match diagnosis.stage {
                    Stage::Parse => UNREADABLE_MANIFEST,
                    Stage::Validation => UNRESOLVED_CATALOG_ENTRY,
                }))),
                message: value(worker.intern(symbols, NameText::from(diagnosis.reason.as_ref()))),
            }
        }
    }
}
