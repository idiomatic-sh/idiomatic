//! Parameter binding validation and leaf AST parameter substitution primitives.

use super::super::super::super::errors::ComparePlanError;
use super::super::super::super::types::{ParamValue, ParameterBindings};
use super::super::constants::{
    OP_ENDS_WITH, OP_EQ, OP_EXCLUDES, OP_MATCHES, OP_NE, OP_NOT_ENDS_WITH, OP_NOT_STARTS_WITH,
    OP_STARTS_WITH, PROP_CAPTURE, PROP_OP, PROP_SOURCE, PROP_START_LINE, PROP_TEXT,
};
use super::super::schema::PlanTextSlice;
use super::super::types::{BoundParams, ParamBindFault};
use ryo_ryoql::pattern::types::{
    InlineFactValue, NodeProperty, NumberSet, ParamDefinition, ParamType, WordSet, WrittenValue,
};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::BTreeMap;

/// Validate declared parameters against caller-supplied `bindings`.
pub(super) fn build_bound_params<'a>(
    params: &'a [ParamDefinition],
    bindings: &'a ParameterBindings,
) -> Result<BoundParams<'a>, ComparePlanError> {
    let mut declared = BTreeMap::new();
    let mut values = BTreeMap::new();
    let mut fault = ParamBindFault::Ok;
    for decl in params {
        let key = PlanTextSlice(decl.name.as_ref());
        if declared.insert(key, decl.param_type).is_some() {
            fault = ParamBindFault::Duplicate(&decl.name);
            break;
        }
        let Some(bound) = bindings.0.get(&decl.name) else {
            fault = ParamBindFault::Missing(&decl.name);
            break;
        };
        let matches_type = matches!(
            (decl.param_type, bound),
            (ParamType::Text, ParamValue::Text(_))
                | (ParamType::Number, ParamValue::Number(_))
                | (ParamType::TextList, ParamValue::TextList(_))
                | (ParamType::NumberList, ParamValue::NumberList(_))
        );
        if !matches_type {
            fault = ParamBindFault::TypeMismatch(&decl.name);
            break;
        }
        values.extend([(key, bound)]);
    }
    match fault {
        ParamBindFault::Ok => Ok(BoundParams { declared, values }),
        ParamBindFault::Duplicate(name) => Err(ComparePlanError::DuplicateParam(name.clone())),
        ParamBindFault::Missing(name) => Err(ComparePlanError::MissingParam(name.clone())),
        ParamBindFault::TypeMismatch(name) => {
            Err(ComparePlanError::ParamTypeMismatch(name.clone()))
        }
    }
}

/// Look up a validated `$name` parameter reference inside `env`.
pub(super) fn lookup_param<'a>(
    env: &BoundParams<'a>,
    name: &WordText,
) -> Result<&'a ParamValue, ComparePlanError> {
    let key = PlanTextSlice(name.as_ref());
    if !env.declared.contains_key(&key) {
        return Err(ComparePlanError::UndeclaredParam(name.clone()));
    }
    env.values
        .get(&key)
        .copied()
        .ok_or_else(|| ComparePlanError::MissingParam(name.clone()))
}

/// Substitute `$param` inside an owned `WordSet`.
fn substitute_word_set(set: WordSet, env: &BoundParams<'_>) -> Result<WordSet, ComparePlanError> {
    match set {
        WordSet::Literal(items) => Ok(WordSet::Literal(items)),
        WordSet::Const(name) => Ok(WordSet::Const(name)),
        WordSet::Param(param) => match lookup_param(env, &param)? {
            ParamValue::TextList(items) => Ok(WordSet::Literal(items.clone())),
            ParamValue::Text(_) | ParamValue::Number(_) | ParamValue::NumberList(_) => {
                Err(ComparePlanError::ParamTypeMismatch(param))
            }
        },
    }
}

/// Substitute `$param` inside an owned `NumberSet`.
fn substitute_number_set(
    set: NumberSet,
    env: &BoundParams<'_>,
) -> Result<NumberSet, ComparePlanError> {
    match set {
        NumberSet::Literal(items) => Ok(NumberSet::Literal(items)),
        NumberSet::Param(param) => match lookup_param(env, &param)? {
            ParamValue::NumberList(items) => Ok(NumberSet::Literal(items.clone())),
            ParamValue::Text(_) | ParamValue::Number(_) | ParamValue::TextList(_) => {
                Err(ComparePlanError::ParamTypeMismatch(param))
            }
        },
    }
}

/// Lower `NodeProperty::Param` into a concrete `NodeProperty`.
fn lower_param_property(
    property: WordText,
    operator: WordText,
    param: WordText,
    env: &BoundParams<'_>,
) -> Result<NodeProperty, ComparePlanError> {
    let bound = lookup_param(env, &param)?;
    let prop_str = property.as_ref();
    let op_str = operator.as_ref();
    let lowered = match bound {
        ParamValue::Text(word) => match (prop_str, op_str) {
            (PROP_TEXT | PROP_SOURCE, OP_STARTS_WITH) => NodeProperty::StartsWith(word.clone()),
            (PROP_TEXT | PROP_SOURCE, OP_NOT_STARTS_WITH) => {
                NodeProperty::NotStartsWith(word.clone())
            }
            (PROP_TEXT | PROP_SOURCE, OP_ENDS_WITH) => NodeProperty::EndsWith(word.clone()),
            (PROP_TEXT | PROP_SOURCE, OP_NOT_ENDS_WITH) => NodeProperty::NotEndsWith(word.clone()),
            (PROP_TEXT | PROP_SOURCE, OP_MATCHES) | (OP_MATCHES, OP_EQ) => {
                NodeProperty::Matches(word.clone())
            }
            (PROP_TEXT | PROP_SOURCE, OP_EXCLUDES) | (OP_EXCLUDES, OP_EQ) => {
                NodeProperty::Excludes(word.clone())
            }
            (PROP_CAPTURE, OP_EQ) => NodeProperty::Capture(word.clone()),
            (PROP_TEXT, OP_EQ) => NodeProperty::Text(word.clone()),
            (PROP_SOURCE, OP_EQ) => NodeProperty::Source(word.clone()),
            (PROP_TEXT | PROP_SOURCE, OP_NE) => {
                NodeProperty::SourceNotIn(WordSet::Literal(vec![word.clone()]))
            }
            (PROP_OP, OP_EQ) => NodeProperty::Op(word.clone()),
            (PROP_OP, OP_NE) => NodeProperty::OpNotIn(WordSet::Literal(vec![word.clone()])),
            _ => NodeProperty::Fact {
                property,
                operator,
                value: InlineFactValue::Bytes(word.clone()),
            },
        },
        ParamValue::Number(num) => {
            if prop_str == PROP_START_LINE && op_str == OP_EQ {
                NodeProperty::StartLine(*num)
            } else {
                NodeProperty::Fact {
                    property,
                    operator,
                    value: InlineFactValue::Number(*num),
                }
            }
        }
        ParamValue::TextList(_) | ParamValue::NumberList(_) => {
            return Err(ComparePlanError::ParamTypeMismatch(param));
        }
    };
    Ok(lowered)
}

/// Substitute `$param` references in one owned `NodeProperty`.
pub(super) fn substitute_node_property(
    prop: NodeProperty,
    env: &BoundParams<'_>,
) -> Result<NodeProperty, ComparePlanError> {
    let out = match prop {
        NodeProperty::OpIn(set) => NodeProperty::OpIn(substitute_word_set(set, env)?),
        NodeProperty::OpNotIn(set) => NodeProperty::OpNotIn(substitute_word_set(set, env)?),
        NodeProperty::SourceIn(set) => NodeProperty::SourceIn(substitute_word_set(set, env)?),
        NodeProperty::SourceNotIn(set) => NodeProperty::SourceNotIn(substitute_word_set(set, env)?),
        NodeProperty::Fact {
            property,
            operator,
            value: InlineFactValue::ByteSet(set),
        } => NodeProperty::Fact {
            property,
            operator,
            value: InlineFactValue::ByteSet(substitute_word_set(set, env)?),
        },
        NodeProperty::Param {
            property,
            operator,
            param,
        } => lower_param_property(property, operator, param, env)?,
        NodeProperty::Matches(_)
        | NodeProperty::Excludes(_)
        | NodeProperty::Capture(_)
        | NodeProperty::Op(_)
        | NodeProperty::Source(_)
        | NodeProperty::StartsWith(_)
        | NodeProperty::NotStartsWith(_)
        | NodeProperty::EndsWith(_)
        | NodeProperty::NotEndsWith(_)
        | NodeProperty::Text(_)
        | NodeProperty::StartLine(_)
        | NodeProperty::LineHead
        | NodeProperty::Fact {
            value: InlineFactValue::Bytes(_) | InlineFactValue::Number(_),
            ..
        }
        | NodeProperty::Join { .. } => prop,
    };
    Ok(out)
}

/// Substitute an owned non-compound leaf `WrittenValue`.
pub(super) fn substitute_value_leaf(
    mut value: WrittenValue,
    env: &BoundParams<'_>,
) -> Result<WrittenValue, ComparePlanError> {
    let out = match &mut value {
        WrittenValue::Param(param) => match lookup_param(env, param)? {
            ParamValue::Text(word) => WrittenValue::Bytes(word.clone()),
            ParamValue::Number(num) => WrittenValue::Number(*num),
            ParamValue::TextList(items) => WrittenValue::ByteSet(WordSet::Literal(items.clone())),
            ParamValue::NumberList(items) => {
                WrittenValue::NumberSet(NumberSet::Literal(items.clone()))
            }
        },
        WrittenValue::ByteSet(set) => {
            let taken = std::mem::replace(set, WordSet::Literal(Vec::new()));
            WrittenValue::ByteSet(substitute_word_set(taken, env)?)
        }
        WrittenValue::NumberSet(set) => {
            let taken = std::mem::replace(set, NumberSet::Literal(Vec::new()));
            WrittenValue::NumberSet(substitute_number_set(taken, env)?)
        }
        WrittenValue::Path(_)
        | WrittenValue::Bytes(_)
        | WrittenValue::TupleSet(_)
        | WrittenValue::Number(_)
        | WrittenValue::Property(..)
        | WrittenValue::Tuple(_)
        | WrittenValue::Call(..)
        | WrittenValue::Add(..)
        | WrittenValue::Subtract(..) => value,
    };
    Ok(out)
}
