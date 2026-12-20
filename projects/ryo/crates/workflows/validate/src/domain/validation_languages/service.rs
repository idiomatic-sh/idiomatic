//! Language vocabulary and declaration resolution for validation.

use super::types::{NamedDeclarations, ValidationLanguagesPoint};
use crate::domain::validation_languages::interface::ValidationLanguagesServicePort;
use instrumentation::Instruments;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_relations::description::types::{KindVocabularies, RelationName};
use ryo_ryoql::check::types::NamedRelationSchema;
use ryo_table::table::types::{ColumnName, ShapeColumn};

/// Resolves language-dependent inputs with the port and instruments selected at the edge.
#[derive(Debug)]
pub(super) struct ValidationLanguagesService<L, I> {
    /// Supplies linked vocabularies and named declarations.
    language: L,
    /// Measures declaration resolution on the caller’s worker.
    instruments: I,
}

impl<L: LanguagePortServicePort<Instruments = I>, I: Instruments> ValidationLanguagesService<L, I> {
    /// Bind the linked languages and measurement kit once for this validator.
    #[must_use = "supply the resolver to the validate use case"]
    pub(super) const fn new(language: L, instruments: I) -> Self {
        Self {
            language,
            instruments,
        }
    }

    /// Preserve the first schema for each name, starting with explicit declarations.
    fn merge_named_declarations(
        &self,
        explicit: Vec<NamedRelationSchema>,
    ) -> Vec<NamedRelationSchema> {
        let mut named: Vec<NamedRelationSchema> = Vec::with_capacity(explicit.len());
        for schema in explicit {
            if !named.iter().any(|existing| existing.name == schema.name) {
                named.push(schema);
            }
        }
        for connection in self.language.connections() {
            for declared in connection.as_ref().walk.named_declarations() {
                let name = <&str>::from(declared.name);
                if !named.iter().any(|existing| existing.name.as_ref() == name) {
                    named.push(NamedRelationSchema {
                        name: RelationName::from(name.to_owned()),
                        columns: declared
                            .columns
                            .iter()
                            .map(|column| ShapeColumn {
                                name: ColumnName::from(<&str>::from(column.name).to_owned()),
                                kind: column.kind,
                            })
                            .collect(),
                    });
                }
            }
        }
        named
    }
}

impl<L: LanguagePortServicePort<Instruments = I>, I: Instruments> ValidationLanguagesServicePort
    for ValidationLanguagesService<L, I>
{
    type Instruments = I;

    fn kind_vocabularies(&self) -> KindVocabularies {
        self.language.kind_vocabularies()
    }

    fn declarations(&self, explicit: NamedDeclarations) -> NamedDeclarations {
        self.instruments
            .measure(ValidationLanguagesPoint::Declarations.into(), || {
                NamedDeclarations(self.merge_named_declarations(explicit.0))
            })
    }
}
