//! Declaration resolution and helpers for `validate` attribution and refusal formatting.

use super::constants::ANONYMOUS_SOURCE;
use super::types::{ValidatePoint, ValidationContext};
use core::fmt;
use instrumentation::Instruments;
use ryo_language::{LanguageConnection, LanguagePort};
use ryo_relations::RelationName;
use ryo_ryoql::syntax::service::{query_source_id_text, sites};
use ryo_ryoql::{Attribution, NamedRelationSchema, QueryOrigin, RefusedKind, RefusedQuery};
use ryo_table::{ColumnName, ShapeColumn};

/// Collect explicit and linked declarations in the context chosen for this validator.
pub(super) fn declarations(
    context: &ValidationContext<impl LanguagePort, impl Instruments>,
    explicit: Vec<NamedRelationSchema>,
) -> Vec<NamedRelationSchema> {
    context
        .instruments
        .measure(ValidatePoint::Declarations.into(), || {
            merge_named_declarations(explicit, context.language.connections())
        })
}

/// Merges explicit named relation schemas before linked language declarations, keeping first match per name.
pub(super) fn merge_named_declarations(
    explicit: Vec<NamedRelationSchema>,
    connections: &[LanguageConnection],
) -> Vec<NamedRelationSchema> {
    let mut named: Vec<NamedRelationSchema> = Vec::with_capacity(explicit.len());
    for schema in explicit {
        if !named.iter().any(|existing| existing.name == schema.name) {
            named.push(schema);
        }
    }
    for connection in connections {
        for declared in connection.walk().named_declarations() {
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

/// Returns the inner origin when attribution points at a non-anonymous source or carries a non-empty trace.
pub(super) fn attributed_origin(attribution: &Attribution) -> Option<&QueryOrigin> {
    match attribution {
        Attribution::Located(origin)
            if <&str>::from(query_source_id_text(&origin.source_id)).as_bytes()
                != ANONYMOUS_SOURCE
                || !sites(&origin.trace).is_empty() =>
        {
            Some(origin)
        }
        Attribution::Located(_) | Attribution::Unlocated => None,
    }
}

/// Writes the query-source location suffix for an attributed origin.
pub(super) fn write_located_suffix(
    origin: &QueryOrigin,
    formatter: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    write!(
        formatter,
        " in query source `{}` at byte {}",
        <&str>::from(query_source_id_text(&origin.source_id)),
        usize::from(origin.span.start),
    )
}

/// Formats a [`RefusedQuery`] with its optional attributed suffix without duplicating `"at byte N"`.
pub(super) fn write_refused_query(
    error: &RefusedQuery,
    formatter: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    if let Some(origin) = attributed_origin(&error.origin) {
        if error.kind == RefusedKind::Syntax {
            fmt::Display::fmt(&error.message, formatter)?;
        } else {
            fmt::Display::fmt(error, formatter)?;
        }
        write_located_suffix(origin, formatter)
    } else {
        fmt::Display::fmt(error, formatter)
    }
}
