//! The `manifest_diagnostic` relation of the language: one row for each manifest the reader refused, and for each `catalog:` requirement
//! no catalog has an entry for, with what was said.

use super::constants::{
    FILE_ORIGIN, PARSE, UNREADABLE_MANIFEST, UNRESOLVED_CATALOG_ENTRY, VALIDATION,
};
use crate::domain::links::interface::Links as _;
use crate::domain::links::service::LinksService;
use crate::domain::links::types::Linked;
use crate::domain::packages::interface::Packages as _;
use crate::domain::packages::service::PackagesService;
use crate::domain::packages::types::{Diagnosed, Stage};
use ryo_language::{ByteSlice, ByteSpan, NameText, Offset, SymbolTable as _, SymbolTableService};

/// Answers the `manifest-diagnostic` rows of the repository's manifests.
pub(crate) struct ManifestDiagnosticItem;

// The reader says a refusal as text, with no place in it a byte span could be made of, so the row is at the origin of the file.
ryo_language::reads! {
    ManifestDiagnosticItem => ryo_language::ManifestDiagnostic, manifests(Linked) |input, symbols|
    model diagnosed: Vec<Diagnosed> = (Some(PackagesService.diagnoses_in(&input.request.files, LinksService.packages_in(input)))) {
        each (diagnosed) as diagnosis {
            row {
                file: value(diagnosis.file),
                span: value(ByteSpan { start: Offset::from(0), end: Offset::from(0) }),
                location_kind: value(SymbolTableService.intern_derived(symbols, ByteSlice::from(&[][..]), NameText::from(FILE_ORIGIN))),
                phase: value(SymbolTableService.intern_derived(symbols, ByteSlice::from(&[][..]), NameText::from(match diagnosis.stage {
                    Stage::Parse => PARSE,
                    Stage::Validation => VALIDATION,
                }))),
                schema: value(SymbolTableService.intern_derived(symbols, ByteSlice::from(&[][..]), NameText::from(diagnosis.read_as.0.as_ref()))),
                code: value(SymbolTableService.intern_derived(symbols, ByteSlice::from(&[][..]), NameText::from(match diagnosis.stage {
                    Stage::Parse => UNREADABLE_MANIFEST,
                    Stage::Validation => UNRESOLVED_CATALOG_ENTRY,
                }))),
                message: value(SymbolTableService.intern_derived(symbols, ByteSlice::from(&[][..]), NameText::from(diagnosis.reason.as_ref()))),
            }
        }
    }
}
