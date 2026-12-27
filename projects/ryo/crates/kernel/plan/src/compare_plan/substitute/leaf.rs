//! Validated parameter bindings and leaf AST parameter substitution helpers.

use super::super::errors::ComparePlanError;
use super::super::types::{ParamValue, ParameterBindings};
use ryo_ryoql::pattern::types::{
    InlineFactValue, NodeProperty, NumberSet, ParamDefinition, ParamType, PatternEdge, WordSet,
    WrittenPattern, WrittenValue,
};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::BTreeMap;

/// Assemble one substituted `PatternEdge` from its popped target `WrittenPattern`.
pub(super) fn build_sub_edge(edge: &PatternEdge, target: WrittenPattern) -> PatternEdge {
    PatternEdge {
        axis: edge.axis.clone(),
        through: edge.through.clone(),
        seal: edge.seal,
        key: edge.key.clone(),
        target,
    }
}

/// Assemble one substituted `WrittenPattern` by draining its substituted edges from `edges_out`.
pub(super) fn build_sub_pattern(
    source: &WrittenPattern,
    properties: Vec<NodeProperty>,
    edge_count: usize,
    alt_lengths: &[usize],
    edges_out: &mut Vec<PatternEdge>,
) -> WrittenPattern {
    let alt_total: usize = alt_lengths.iter().sum();
    let total_edges = edge_count + alt_total;
    let start = edges_out.len().saturating_sub(total_edges);
    let mut drained = edges_out.drain(start..);
    let edges: Vec<PatternEdge> = drained.by_ref().take(edge_count).collect();
    let edge_alternatives: Vec<Vec<PatternEdge>> = alt_lengths
        .iter()
        .map(|&len| drained.by_ref().take(len).collect())
        .collect();
    WrittenPattern {
        bind: source.bind.clone(),
        head: source.head.clone(),
        class: source.class,
        spatial: source.spatial.clone(),
        properties,
        edges,
        edge_alternatives,
    }
}

/// Pop the last `count` substituted arguments and push a `WrittenValue::Call`.
pub(super) fn finish_call_value(func: &WordText, results: &mut Vec<WrittenValue>, count: usize) {
    let start = results.len().saturating_sub(count);
    let args = results.drain(start..).collect();
    results.push(WrittenValue::Call(func.clone(), args));
}

/// Validated parameter binding map keyed by declared parameter name.
pub(super) struct BoundParams<'a> {
    /// Declared parameter types from the query header.
    declared: BTreeMap<&'a str, ParamType>,
    /// Caller-supplied values verified against `declared`.
    values: BTreeMap<&'a str, &'a ParamValue>,
}

/// Closed validation fault recorded while checking declared parameter bindings.
enum ParamBindFault<'a> {
    /// All inspected declarations matched their bindings.
    Ok,
    /// Two parameter declarations shared the same name.
    Duplicate(&'a WordText),
    /// A declared parameter had no caller-supplied binding.
    Missing(&'a WordText),
    /// A caller-supplied binding had the wrong `ParamType`.
    TypeMismatch(&'a WordText),
}

impl<'a> BoundParams<'a> {
    /// Validate every declared parameter against `bindings` before substituting the AST.
    pub(super) fn validate(
        params: &'a [ParamDefinition],
        bindings: &'a ParameterBindings,
    ) -> Result<Self, ComparePlanError> {
        let mut declared = BTreeMap::new();
        let mut values = BTreeMap::new();
        let mut fault = ParamBindFault::Ok;
        for decl in params {
            if declared
                .insert(decl.name.as_ref(), decl.param_type)
                .is_some()
            {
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
            values.extend([(decl.name.as_ref(), bound)]);
        }
        match fault {
            ParamBindFault::Ok => Ok(Self { declared, values }),
            ParamBindFault::Duplicate(name) => Err(ComparePlanError::DuplicateParam(name.clone())),
            ParamBindFault::Missing(name) => Err(ComparePlanError::MissingParam(name.clone())),
            ParamBindFault::TypeMismatch(name) => {
                Err(ComparePlanError::ParamTypeMismatch(name.clone()))
            }
        }
    }

    /// Resolve a `$name` reference to its validated `ParamValue`.
    pub(super) fn lookup(&self, name: &WordText) -> Result<&'a ParamValue, ComparePlanError> {
        if !self.declared.contains_key(name.as_ref()) {
            return Err(ComparePlanError::UndeclaredParam(name.clone()));
        }
        self.values
            .get(name.as_ref())
            .copied()
            .ok_or_else(|| ComparePlanError::MissingParam(name.clone()))
    }

    /// Substitute parameters inside one `WordSet`.
    pub(super) fn sub_word_set(&self, set: &WordSet) -> Result<WordSet, ComparePlanError> {
        match set {
            WordSet::Literal(items) => Ok(WordSet::Literal(items.clone())),
            WordSet::Const(name) => Ok(WordSet::Const(name.clone())),
            WordSet::Param(param) => match self.lookup(param)? {
                ParamValue::TextList(items) => Ok(WordSet::Literal(items.clone())),
                ParamValue::Text(_) | ParamValue::Number(_) | ParamValue::NumberList(_) => {
                    Err(ComparePlanError::ParamTypeMismatch(param.clone()))
                }
            },
        }
    }

    /// Substitute parameters inside one `NumberSet`.
    pub(super) fn sub_number_set(&self, set: &NumberSet) -> Result<NumberSet, ComparePlanError> {
        match set {
            NumberSet::Literal(items) => Ok(NumberSet::Literal(items.clone())),
            NumberSet::Param(param) => match self.lookup(param)? {
                ParamValue::NumberList(items) => Ok(NumberSet::Literal(items.clone())),
                ParamValue::Text(_) | ParamValue::Number(_) | ParamValue::TextList(_) => {
                    Err(ComparePlanError::ParamTypeMismatch(param.clone()))
                }
            },
        }
    }

    /// Lower a parameterized inline `NodeProperty::Param` into its concrete `NodeProperty`.
    fn lower_param_property(
        &self,
        property: &WordText,
        operator: &WordText,
        param: &WordText,
    ) -> Result<NodeProperty, ComparePlanError> {
        let bound = self.lookup(param)?;
        let prop_str = property.as_ref();
        let op_str = operator.as_ref();
        match bound {
            ParamValue::Text(word) => match (prop_str, op_str) {
                ("text" | "source", "starts_with") => Ok(NodeProperty::StartsWith(word.clone())),
                ("text" | "source", "not starts_with") => {
                    Ok(NodeProperty::NotStartsWith(word.clone()))
                }
                ("text" | "source", "ends_with") => Ok(NodeProperty::EndsWith(word.clone())),
                ("text" | "source", "not ends_with") => Ok(NodeProperty::NotEndsWith(word.clone())),
                ("text" | "source", "matches") | ("matches", "=") => {
                    Ok(NodeProperty::Matches(word.clone()))
                }
                ("text" | "source", "excludes") | ("excludes", "=") => {
                    Ok(NodeProperty::Excludes(word.clone()))
                }
                ("capture", "=") => Ok(NodeProperty::Capture(word.clone())),
                ("text", "=") => Ok(NodeProperty::Text(word.clone())),
                ("source", "=") => Ok(NodeProperty::Source(word.clone())),
                ("text" | "source", "!=") => Ok(NodeProperty::SourceNotIn(WordSet::Literal(vec![
                    word.clone(),
                ]))),
                ("op", "=") => Ok(NodeProperty::Op(word.clone())),
                ("op", "!=") => Ok(NodeProperty::OpNotIn(WordSet::Literal(vec![word.clone()]))),
                _ => Ok(NodeProperty::Fact {
                    property: property.clone(),
                    operator: operator.clone(),
                    value: InlineFactValue::Bytes(word.clone()),
                }),
            },
            ParamValue::Number(num) => {
                if prop_str == "start_line" && op_str == "=" {
                    Ok(NodeProperty::StartLine(*num))
                } else {
                    Ok(NodeProperty::Fact {
                        property: property.clone(),
                        operator: operator.clone(),
                        value: InlineFactValue::Number(*num),
                    })
                }
            }
            ParamValue::TextList(_) | ParamValue::NumberList(_) => {
                Err(ComparePlanError::ParamTypeMismatch(param.clone()))
            }
        }
    }

    /// Substitute parameters inside one `NodeProperty`.
    pub(super) fn sub_node_property(
        &self,
        prop: &NodeProperty,
    ) -> Result<NodeProperty, ComparePlanError> {
        match prop {
            NodeProperty::OpIn(set) => Ok(NodeProperty::OpIn(self.sub_word_set(set)?)),
            NodeProperty::OpNotIn(set) => Ok(NodeProperty::OpNotIn(self.sub_word_set(set)?)),
            NodeProperty::SourceIn(set) => Ok(NodeProperty::SourceIn(self.sub_word_set(set)?)),
            NodeProperty::SourceNotIn(set) => {
                Ok(NodeProperty::SourceNotIn(self.sub_word_set(set)?))
            }
            NodeProperty::Fact {
                property,
                operator,
                value: InlineFactValue::ByteSet(set),
            } => Ok(NodeProperty::Fact {
                property: property.clone(),
                operator: operator.clone(),
                value: InlineFactValue::ByteSet(self.sub_word_set(set)?),
            }),
            NodeProperty::Param {
                property,
                operator,
                param,
            } => self.lower_param_property(property, operator, param),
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
            | NodeProperty::Join { .. } => Ok(prop.clone()),
        }
    }

    /// Substitute parameters inside a non-compound leaf `WrittenValue`.
    pub(super) fn sub_value_leaf(
        &self,
        value: &WrittenValue,
    ) -> Result<WrittenValue, ComparePlanError> {
        match value {
            WrittenValue::Param(param) => Ok(match self.lookup(param)? {
                ParamValue::Text(word) => WrittenValue::Bytes(word.clone()),
                ParamValue::Number(num) => WrittenValue::Number(*num),
                ParamValue::TextList(items) => {
                    WrittenValue::ByteSet(WordSet::Literal(items.clone()))
                }
                ParamValue::NumberList(items) => {
                    WrittenValue::NumberSet(NumberSet::Literal(items.clone()))
                }
            }),
            WrittenValue::ByteSet(set) => Ok(WrittenValue::ByteSet(self.sub_word_set(set)?)),
            WrittenValue::NumberSet(set) => Ok(WrittenValue::NumberSet(self.sub_number_set(set)?)),
            WrittenValue::Path(_)
            | WrittenValue::Bytes(_)
            | WrittenValue::TupleSet(_)
            | WrittenValue::Number(_)
            | WrittenValue::Property(..)
            | WrittenValue::Tuple(_)
            | WrittenValue::Call(..)
            | WrittenValue::Add(..)
            | WrittenValue::Subtract(..) => Ok(value.clone()),
        }
    }
}
