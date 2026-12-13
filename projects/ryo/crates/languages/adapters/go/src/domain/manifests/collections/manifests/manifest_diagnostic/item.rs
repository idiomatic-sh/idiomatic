//! The `manifest_diagnostic` relation of the language: one row for each `go.mod` or `go.work` the tool refused, with what it said.

use super::constants::{
    FILE_ORIGIN, INVALID_MODULE, INVALID_WORKSPACE, MODULE_SCHEMA, PARSE, WORKSPACE_SCHEMA,
};
use crate::domain::links::types::Linked;
use crate::domain::manifests::types::ManifestModules as _;
use crate::domain::manifests::types::ManifestSymbols as _;
use crate::domain::modules::interface::ModuleProjection as _;
use crate::domain::modules::types::{Diagnosed, Manifestness};
use ryo_language::{ByteSlice, SymbolTable as _};
use ryo_language::{ByteSpan, ManifestDiagnostic, NameText, Offset};

/// The reader the `project` contract hands the `manifest_diagnostic` relation to, which reads its rows from the manifests the tool refused.
pub(crate) struct ManifestDiagnosticItem;

// The tool says a refusal as text, with no place in it a byte span could be made of, so the row is at the origin of the file.
ryo_language::reads! {
    ManifestDiagnosticItem => ManifestDiagnostic, manifests(Linked) |input, symbols|
    model diagnosed: Vec<Diagnosed> = (Some(Self::MODULES.diagnoses_in(&input.derived.modules, input.request.files))) {
        each (diagnosed) as diagnosis {
            row {
                file: value(diagnosis.file),
                span: value(ByteSpan { start: Offset::from(0), end: Offset::from(0) }),
                location_kind: value(Self::TABLE.intern_derived(symbols,ByteSlice::from(&[][..]), NameText::from(FILE_ORIGIN))),
                phase: value(Self::TABLE.intern_derived(symbols,ByteSlice::from(&[][..]), NameText::from(PARSE))),
                schema: value(Self::TABLE.intern_derived(symbols,ByteSlice::from(&[][..]), NameText::from(match diagnosis.manifest {
                    Manifestness::Workspace => WORKSPACE_SCHEMA,
                    Manifestness::Module | Manifestness::Other => MODULE_SCHEMA,
                }))),
                code: value(Self::TABLE.intern_derived(symbols,ByteSlice::from(&[][..]), NameText::from(match diagnosis.manifest {
                    Manifestness::Workspace => INVALID_WORKSPACE,
                    Manifestness::Module | Manifestness::Other => INVALID_MODULE,
                }))),
                message: value(Self::TABLE.intern_derived(symbols,ByteSlice::from(&[][..]), NameText::from(diagnosis.reason.0.as_ref()))),
            }
        }
    }
}
