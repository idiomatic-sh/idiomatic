//! Typing for `select`, two-source `join`, and fragment relation contracts.

use crate::lower::types::WrittenText;
use crate::typing::concepts::checks::service::{
    alias_text, kinds_equal_compatible, resolve_col_ref,
};
use crate::typing::concepts::conditions::service::{ConditionTypes, type_applied, type_operand};
use crate::typing::concepts::resolve::service::{
    SourceTypes, find_step, resolve_relation_step, step_identity,
};
use crate::typing::constants::{
    MSG_RETURNED_STEP_MISSING, TYPE_FILE, TYPE_FLAG, TYPE_INTEGER, TYPE_NODE, TYPE_NUMBER,
    TYPE_SPAN, TYPE_SYMBOL, TYPE_TEXT,
};
use crate::typing::errors::TypingError;
use crate::typing::types::{
    ColumnKey, FieldIndex, JoinSideAlias, KindCompat, NativeEdges, OperandKind, RelationLookupKey,
    SideColumn, TypeWord, TypedStep, TypingState,
};
use instrumentation::Instruments;
use ryo_operators::StepScope;
use ryo_relations::Vocabulary;
use ryo_relations::description::types::ColumnDescription;
use ryo_ryoql::syntax::service::{type_name_text, written_literal_text, written_name_text};
use ryo_ryoql::{
    ArgumentValue, Columns, FragmentContract, Joining, ParameterType, QueryOrigin,
    RelationSignature, Renaming, Select, SelectedValue, StepName,
};
use ryo_table::{CellKind, ColumnName};

/// Resolve select inputs, filter validity and projected column types.
#[derive(Debug)]
pub(crate) struct SelectTypes<'i, I> {
    /// Shared with the typing service.
    instruments: &'i I,
    /// Resolve a select source to its complete typed schema.
    sources: SourceTypes<'i, I>,
    /// Check all filters of a select against its resolved inputs.
    conditions: ConditionTypes<'i, I>,
}

impl<'i, I: Instruments> SelectTypes<'i, I> {
    /// Bind type checking to the selected instruments.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self {
            conditions: ConditionTypes::new(instruments),
            sources: SourceTypes::new(instruments),
            instruments,
        }
    }

    /// Type a `Select` expression (single source or 2-way `Join`).
    pub(crate) fn type_select(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        select: &Select,
    ) -> Result<TypedStep, TypingError> {
        let point = concat!(module_path!(), stringify!(::type_select)).into();
        self.instruments.measure(point, || {
            let left = self.sources.resolve_source(state, &select.from)?;
            match &select.join {
                Joining::Alone => {
                    self.conditions.check_conditions(
                        state,
                        &select.filters,
                        &left.fields,
                        &[],
                        &[],
                    )?;
                    let fields = project_select(state, &select.columns, &left.fields, &[], &[])?;
                    let native_edges = if left.native_edges == NativeEdges::Native
                        && matches!(select.columns, Columns::Every)
                    {
                        NativeEdges::Native
                    } else {
                        NativeEdges::Other
                    };
                    Ok(TypedStep {
                        name: Some(name.clone()),
                        fields,
                        scope: left.scope,
                        native_edges,
                    })
                }
                Joining::Joined(join) => {
                    let right = self.sources.resolve_source(state, &join.source)?;
                    let left_alias = alias_text(&select.from.alias);
                    let right_alias = alias_text(&join.source.alias);
                    let mut combined = left.fields.clone();
                    let left_len = combined.len();
                    combined.extend(right.fields.iter().cloned());
                    let mut sides = Vec::new();
                    let mut known_aliases = Vec::new();
                    for (alias, fields, offset) in [
                        (left_alias, &left.fields, 0_usize),
                        (right_alias, &right.fields, left_len),
                    ] {
                        let Some(alias) = alias else {
                            continue;
                        };
                        known_aliases.push(alias);
                        for (index, column) in fields.iter().enumerate() {
                            sides.push(SideColumn {
                                alias,
                                column: ColumnKey(column.name.as_ref()),
                                index: FieldIndex(offset + index),
                            });
                        }
                    }
                    let mut has_anchored_key = false;
                    let mut has_span_key = false;
                    let resolve = |column| {
                        resolve_col_ref(state.span, column, &combined, &sides, &known_aliases)
                    };
                    for key in &join.on {
                        let l_kind = resolve(&key.left)?.kind;
                        let r_kind = resolve(&key.right)?.kind;
                        if kinds_equal_compatible(l_kind, r_kind) == KindCompat::Incompatible {
                            return Err(TypingError::KindMismatch { span: state.span });
                        }
                        match l_kind {
                            CellKind::File | CellKind::Node => has_anchored_key = true,
                            CellKind::Span => has_span_key = true,
                            CellKind::Symbol | CellKind::Number | CellKind::Flag => {}
                        }
                    }
                    let cross_input =
                        left.scope == StepScope::CrossFile || right.scope == StepScope::CrossFile;
                    if cross_input && has_span_key && !has_anchored_key {
                        return Err(TypingError::CrossFileSpanKey { span: state.span });
                    }
                    self.conditions.check_conditions(
                        state,
                        &select.filters,
                        &combined,
                        &sides,
                        &known_aliases,
                    )?;
                    let fields =
                        project_select(state, &select.columns, &combined, &sides, &known_aliases)?;
                    let scope = if left.scope == StepScope::PerFile
                        && right.scope == StepScope::PerFile
                        && (has_anchored_key || has_span_key)
                    {
                        StepScope::PerFile
                    } else {
                        StepScope::CrossFile
                    };
                    Ok(TypedStep {
                        name: Some(name.clone()),
                        fields,
                        scope,
                        native_edges: NativeEdges::Other,
                    })
                }
            }
        })
    }
}

/// Type projected select items (including computed scalar functions).
fn project_select(
    state: &TypingState<'_>,
    columns: &Columns,
    fields: &[ColumnDescription],
    sides: &[SideColumn<'_>],
    known_aliases: &[JoinSideAlias<'_>],
) -> Result<Vec<ColumnDescription>, TypingError> {
    match columns {
        Columns::Every => Ok(fields.to_vec()),
        Columns::Listed(listed) => {
            let mut out = Vec::with_capacity(listed.len());
            for item in listed {
                match &item.column {
                    SelectedValue::Column(col_ref) => {
                        let mut col =
                            resolve_col_ref(state.span, col_ref, fields, sides, known_aliases)?
                                .clone();
                        if let Renaming::Renamed(rename) = &item.rename {
                            col.name = rename.clone();
                        }
                        out.push(col);
                    }
                    SelectedValue::Applied(applied) => {
                        let _kind = type_applied(state, applied, fields, sides, known_aliases)?;
                        let col_name = match &item.rename {
                            Renaming::Renamed(rename) => rename.clone(),
                            Renaming::Unchanged => ColumnName::from(String::new()),
                        };
                        out.push(ColumnDescription {
                            name: col_name,
                            kind: CellKind::Symbol,
                            words: Vocabulary::Open,
                        });
                    }
                    SelectedValue::Constant(operand) => {
                        let kind =
                            match type_operand(state, operand, fields, sides, known_aliases)? {
                                OperandKind::Number
                                | OperandKind::Parameter(ParameterType::Number) => CellKind::Number,
                                OperandKind::Column(cell_kind) => cell_kind,
                                OperandKind::Text | OperandKind::Parameter(_) => CellKind::Symbol,
                            };
                        let col_name = match &item.rename {
                            Renaming::Renamed(rename) => rename.clone(),
                            Renaming::Unchanged => ColumnName::from(String::new()),
                        };
                        out.push(ColumnDescription {
                            name: col_name,
                            kind,
                            words: Vocabulary::Open,
                        });
                    }
                }
            }
            Ok(out)
        }
    }
}

/// Check fragment input contracts before a fragment's first expanded step.
pub(crate) fn check_fragment_inputs(
    state: &TypingState<'_>,
    contract: &FragmentContract,
) -> Result<(), TypingError> {
    for input in &contract.inputs {
        let mut origin = contract.origin.clone();
        origin.span = input.span;
        let input_name: &str = written_name_text(&input.name).into();
        let source_step =
            match &input.value {
                ArgumentValue::Text(rel) => {
                    let rel_name: &str = written_literal_text(rel).into();
                    resolve_relation_step(state, RelationLookupKey(rel_name), input.span).map_err(
                        |err| TypingError::FragmentContract {
                            message: WrittenText::from(err.to_string()),
                            origin: Box::new(origin.clone()),
                        },
                    )?
                }
                ArgumentValue::Step(step) => find_step(state, step).cloned().map_err(|err| {
                    TypingError::FragmentContract {
                        message: WrittenText::from(err.to_string()),
                        origin: Box::new(origin.clone()),
                    }
                })?,
                ArgumentValue::Word(_) => {
                    return Err(TypingError::FragmentContract {
                        message: WrittenText::from(format!(
                            "input `{input_name}` did not link to a visible relation or step"
                        )),
                        origin: Box::new(origin),
                    });
                }
                ArgumentValue::Number(_)
                | ArgumentValue::Parameter(_)
                | ArgumentValue::List(_)
                | ArgumentValue::Map(_) => {
                    return Err(TypingError::FragmentContract {
                        message: WrittenText::from(format!(
                            "input `{input_name}` is not a relation source"
                        )),
                        origin: Box::new(origin),
                    });
                }
            };
        check_relation_signature(&source_step.fields, &input.relation, origin)?;
    }
    Ok(())
}

/// Check fragment output contract after the fragment's result step.
pub(crate) fn check_fragment_output(
    state: &TypingState<'_>,
    contract: &FragmentContract,
) -> Result<(), TypingError> {
    let fields = state
        .steps
        .iter()
        .find_map(|step| {
            let name = step.name.as_ref()?;
            (step_identity(name) == Some(contract.result)).then_some(step.fields.as_slice())
        })
        .ok_or_else(|| TypingError::FragmentContract {
            message: WrittenText::from(MSG_RETURNED_STEP_MISSING.to_owned()),
            origin: Box::new(contract.origin.clone()),
        })?;
    check_relation_signature(fields, &contract.output, contract.origin.clone())
}

/// Check a relation signature against actual typed columns.
fn check_relation_signature(
    actual: &[ColumnDescription],
    expected: &RelationSignature,
    origin: QueryOrigin,
) -> Result<(), TypingError> {
    for (place, expected_col) in expected.columns.iter().enumerate() {
        let type_str: &str = type_name_text(&expected_col.kind).into();
        let Some(expected_kind) = relation_cell_kind_named(TypeWord(type_str)) else {
            return Err(TypingError::FragmentContract {
                message: WrittenText::from(format!("unknown relation cell type `{type_str}`")),
                origin: Box::new(origin),
            });
        };
        let named = actual.iter().find(|col| col.name == expected_col.name);
        if named.is_none_or(|col| col.kind != expected_kind) {
            let found = named.or_else(|| actual.get(place));
            return Err(TypingError::FragmentContract {
                message: WrittenText::from(match found {
                    Some(col) => format!(
                        "expected column `{}` of type `{type_str}`, found `{}` of type `{:?}`",
                        expected_col.name.as_ref(),
                        col.name.as_ref(),
                        col.kind
                    ),
                    None => format!(
                        "expected {} columns, found {}",
                        expected.columns.len(),
                        actual.len()
                    ),
                }),
                origin: Box::new(origin),
            });
        }
    }
    Ok(())
}

/// Map a RyoQL relation signature cell type word to [`CellKind`].
fn relation_cell_kind_named(name: TypeWord<'_>) -> Option<CellKind> {
    match name.0 {
        TYPE_NODE => Some(CellKind::Node),
        TYPE_TEXT | TYPE_SYMBOL => Some(CellKind::Symbol),
        TYPE_FILE => Some(CellKind::File),
        TYPE_SPAN => Some(CellKind::Span),
        TYPE_INTEGER | TYPE_NUMBER => Some(CellKind::Number),
        TYPE_FLAG => Some(CellKind::Flag),
        _ => None,
    }
}
