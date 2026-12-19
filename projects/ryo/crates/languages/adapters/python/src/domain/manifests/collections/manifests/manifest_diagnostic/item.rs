//! Publish actual requested manifest identities and genuine parser locations.
use super::constants;
use crate::domain::{
    links::types::Linked,
    packages::types::{Location, ManifestValidations, Phase},
};
/// Independent metadata validator rows.
pub(crate) struct ManifestDiagnosticItem;
ryo_language::reads! {
    ManifestDiagnosticItem => ryo_language::ManifestDiagnostic, manifests(Linked) |input, symbols, _kit, worker|
    model validations: ManifestValidations = (Some(input.derived.manifest_validation.clone())) {
        each (&validations.incomplete) as reason {
            partial reason.0.as_ref() => ryo_language::Missing::Any;
        }
        each (&validations.files) as file {
            each (&file.validation.incomplete) as reason {
                partial reason.0.as_ref() => ryo_language::Missing::Any;
            }
            each (&file.validation.diagnostics) as diagnostic {
                row {
                    file: value(file.file),
                    span: value(match diagnostic.location { Location::Span(span) => span, Location::FileOrigin => ryo_language::ByteSpan { start: ryo_language::Offset::from(0), end: ryo_language::Offset::from(0) } }),
                    location_kind: value(worker.intern(symbols, ryo_language::NameText::from(match diagnostic.location { Location::Span(_) => constants::SPAN, Location::FileOrigin => constants::FILE_ORIGIN }))),
                    phase: value(worker.intern(symbols, ryo_language::NameText::from(match diagnostic.phase { Phase::Parse => constants::PARSE, Phase::Validation => constants::VALIDATION }))),
                    schema: value(worker.intern(symbols, ryo_language::NameText::from(constants::PROJECT_SCHEMA))),
                    code: value(worker.intern(symbols, ryo_language::NameText::from(match diagnostic.phase { Phase::Parse => constants::INVALID_TOML, Phase::Validation => constants::INVALID_PROJECT_METADATA }))),
                    message: value(worker.intern(symbols, ryo_language::NameText::from(diagnostic.message.0.as_ref()))),
                }
            }
        }
    }
}
