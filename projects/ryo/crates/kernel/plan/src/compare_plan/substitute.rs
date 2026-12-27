//! Static parameter validation and AST substitution before structural or Stage-2 lowering.

mod pred;

use self::pred::sub_opt_pred;
use super::errors::ComparePlanError;
use super::types::{ParamValue, ParameterBindings};
use crate::pattern_plan::types::PatternFault;
use ryo_ryoql::pattern::types::{
    ConstDefinition, ConstValue, InlineFactValue, NodeProperty, NumberSet, ParamDefinition,
    ParamType, PatternDefinition, PatternEdge, QueryProgram, StepDefinition, WordSet, WrapperStep,
    WrittenClause, WrittenCompareClause, WrittenCompareEmitField, WrittenComparison,
    WrittenExtractClause, WrittenExtractColumn, WrittenOrBranches, WrittenPattern, WrittenValue,
};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::BTreeMap;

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
    fn lookup(&self, name: &WordText) -> Result<&'a ParamValue, ComparePlanError> {
        if !self.declared.contains_key(name.as_ref()) {
            return Err(ComparePlanError::UndeclaredParam(name.clone()));
        }
        self.values
            .get(name.as_ref())
            .copied()
            .ok_or_else(|| ComparePlanError::MissingParam(name.clone()))
    }
}

/// Substitute all `$param` references in `program` into native AST constants and sets.
pub(super) fn substitute_program(
    program: QueryProgram,
    bindings: &ParameterBindings,
) -> Result<QueryProgram, ComparePlanError> {
    let env = BoundParams::validate(&program.params, bindings)?;
    let patterns = program
        .patterns
        .iter()
        .map(|def| sub_pattern_def(def, &env))
        .collect::<Result<Vec<_>, _>>()?;
    let steps = program
        .steps
        .iter()
        .map(|def| sub_step_def(def, &env))
        .collect::<Result<Vec<_>, _>>()?;
    let consts = program
        .consts
        .iter()
        .map(|def| sub_const_def(def, &env))
        .collect::<Result<Vec<_>, _>>()?;
    let match_clauses = program
        .match_clauses
        .iter()
        .map(|clause| sub_match_clause(clause, &env))
        .collect::<Result<Vec<_>, _>>()?;
    let extract_clauses = program
        .extract_clauses
        .iter()
        .map(|clause| sub_extract_clause(clause, &env))
        .collect::<Result<Vec<_>, _>>()?;
    let compare_clauses = program
        .compare_clauses
        .iter()
        .map(|clause| sub_compare_clause(clause, &env))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(QueryProgram {
        params: program.params,
        patterns,
        steps,
        consts,
        match_clauses,
        extract_clauses,
        compare_clauses,
    })
}

/// Substitute parameters inside a `pattern` declaration.
fn sub_pattern_def(
    def: &PatternDefinition,
    env: &BoundParams<'_>,
) -> Result<PatternDefinition, ComparePlanError> {
    Ok(PatternDefinition {
        name: def.name.clone(),
        body: sub_pattern(&def.body, env)?,
        alternatives: def
            .alternatives
            .iter()
            .map(|alt| sub_pattern(alt, env))
            .collect::<Result<Vec<_>, _>>()?,
    })
}

/// Substitute parameters inside a `step` declaration.
fn sub_step_def(
    def: &StepDefinition,
    env: &BoundParams<'_>,
) -> Result<StepDefinition, ComparePlanError> {
    Ok(StepDefinition {
        name: def.name.clone(),
        first_branch: sub_wrapper_step(&def.first_branch, env)?,
        alternatives: def
            .alternatives
            .iter()
            .map(|alt| sub_wrapper_step(alt, env))
            .collect::<Result<Vec<_>, _>>()?,
    })
}

/// Substitute parameters inside one wrapper branch.
fn sub_wrapper_step(
    step: &WrapperStep,
    env: &BoundParams<'_>,
) -> Result<WrapperStep, ComparePlanError> {
    Ok(WrapperStep {
        kind: step.kind.clone(),
        field: step.field.clone(),
        properties: step
            .properties
            .iter()
            .map(|prop| sub_node_property(prop, env))
            .collect::<Result<Vec<_>, _>>()?,
    })
}

/// Substitute parameters inside a `const` declaration.
fn sub_const_def(
    def: &ConstDefinition,
    env: &BoundParams<'_>,
) -> Result<ConstDefinition, ComparePlanError> {
    let value = match &def.value {
        ConstValue::Words(items) => ConstValue::Words(items.clone()),
        ConstValue::Tuples(rows) => ConstValue::Tuples(rows.clone()),
        ConstValue::Param(param) => match env.lookup(param)? {
            ParamValue::TextList(items) => ConstValue::Words(items.clone()),
            ParamValue::Text(_) | ParamValue::Number(_) | ParamValue::NumberList(_) => {
                return Err(ComparePlanError::ParamTypeMismatch(param.clone()));
            }
        },
    };
    Ok(ConstDefinition {
        name: def.name.clone(),
        value,
    })
}

/// Substitute parameters inside one `WordSet`.
fn sub_word_set(set: &WordSet, env: &BoundParams<'_>) -> Result<WordSet, ComparePlanError> {
    match set {
        WordSet::Literal(items) => Ok(WordSet::Literal(items.clone())),
        WordSet::Const(name) => Ok(WordSet::Const(name.clone())),
        WordSet::Param(param) => match env.lookup(param)? {
            ParamValue::TextList(items) => Ok(WordSet::Literal(items.clone())),
            ParamValue::Text(_) | ParamValue::Number(_) | ParamValue::NumberList(_) => {
                Err(ComparePlanError::ParamTypeMismatch(param.clone()))
            }
        },
    }
}

/// Substitute parameters inside one `NumberSet`.
fn sub_number_set(set: &NumberSet, env: &BoundParams<'_>) -> Result<NumberSet, ComparePlanError> {
    match set {
        NumberSet::Literal(items) => Ok(NumberSet::Literal(items.clone())),
        NumberSet::Param(param) => match env.lookup(param)? {
            ParamValue::NumberList(items) => Ok(NumberSet::Literal(items.clone())),
            ParamValue::Text(_) | ParamValue::Number(_) | ParamValue::TextList(_) => {
                Err(ComparePlanError::ParamTypeMismatch(param.clone()))
            }
        },
    }
}

/// Lower a parameterized inline `NodeProperty::Param` into its concrete `NodeProperty`.
fn lower_param_property(
    property: &WordText,
    operator: &WordText,
    param: &WordText,
    env: &BoundParams<'_>,
) -> Result<NodeProperty, ComparePlanError> {
    let bound = env.lookup(param)?;
    let prop_str = property.as_ref();
    let op_str = operator.as_ref();
    match bound {
        ParamValue::Text(word) => match (prop_str, op_str) {
            ("text" | "source", "starts_with") => Ok(NodeProperty::StartsWith(word.clone())),
            ("text" | "source", "not starts_with") => Ok(NodeProperty::NotStartsWith(word.clone())),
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
fn sub_node_property(
    prop: &NodeProperty,
    env: &BoundParams<'_>,
) -> Result<NodeProperty, ComparePlanError> {
    match prop {
        NodeProperty::OpIn(set) => Ok(NodeProperty::OpIn(sub_word_set(set, env)?)),
        NodeProperty::OpNotIn(set) => Ok(NodeProperty::OpNotIn(sub_word_set(set, env)?)),
        NodeProperty::SourceIn(set) => Ok(NodeProperty::SourceIn(sub_word_set(set, env)?)),
        NodeProperty::SourceNotIn(set) => Ok(NodeProperty::SourceNotIn(sub_word_set(set, env)?)),
        NodeProperty::Fact {
            property,
            operator,
            value: InlineFactValue::ByteSet(set),
        } => Ok(NodeProperty::Fact {
            property: property.clone(),
            operator: operator.clone(),
            value: InlineFactValue::ByteSet(sub_word_set(set, env)?),
        }),
        NodeProperty::Param {
            property,
            operator,
            param,
        } => lower_param_property(property, operator, param, env),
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

/// Explicit post-order stack step for iterative parameter substitution inside `WrittenPattern`.
enum SubPatternTask<'a> {
    /// Enter `pattern` and push its edges/alternatives onto the work stack.
    Enter(&'a WrittenPattern),
    /// Assemble one `PatternEdge` from the top substituted target `WrittenPattern`.
    FinishEdge(&'a PatternEdge),
    /// Assemble one `WrittenPattern` from its substituted edges and alternative branches.
    FinishPattern {
        /// Source pattern metadata (`bind`, `head`, `class`, `spatial`).
        source: &'a WrittenPattern,
        /// Substituted inline node properties.
        properties: Vec<NodeProperty>,
        /// Number of direct edges on `edges_out` belonging to this pattern.
        edge_count: usize,
        /// Number of edges in each alternative branch in original order.
        alt_lengths: Vec<usize>,
    },
}

/// Push edge-substitution tasks for `edges` in reverse so `edges_out` preserves source order.
fn push_sub_edges<'a>(edges: &'a [PatternEdge], work: &mut Vec<SubPatternTask<'a>>) {
    for edge in edges.iter().rev() {
        work.push(SubPatternTask::FinishEdge(edge));
        work.push(SubPatternTask::Enter(&edge.target));
    }
}

/// Push edge-substitution tasks for alternative edge branches in reverse source order.
fn push_sub_alt_branches<'a>(branches: &'a [Vec<PatternEdge>], work: &mut Vec<SubPatternTask<'a>>) {
    for branch in branches.iter().rev() {
        push_sub_edges(branch, work);
    }
}

/// Assemble one substituted `PatternEdge` from its popped target `WrittenPattern`.
fn build_sub_edge(edge: &PatternEdge, target: WrittenPattern) -> PatternEdge {
    PatternEdge {
        axis: edge.axis.clone(),
        through: edge.through.clone(),
        seal: edge.seal,
        key: edge.key.clone(),
        target,
    }
}

/// Assemble one substituted `WrittenPattern` by draining its substituted edges from `edges_out`.
fn build_sub_pattern(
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

/// Substitute parameters iteratively inside a `WrittenPattern` without call-stack recursion.
fn sub_pattern(
    tree: &WrittenPattern,
    env: &BoundParams<'_>,
) -> Result<WrittenPattern, ComparePlanError> {
    let mut work = vec![SubPatternTask::Enter(tree)];
    let mut patterns_out: Vec<WrittenPattern> = Vec::new();
    let mut edges_out: Vec<PatternEdge> = Vec::new();
    while let Some(task) = work.pop() {
        match task {
            SubPatternTask::Enter(cur) => {
                let properties = cur
                    .properties
                    .iter()
                    .map(|prop| sub_node_property(prop, env))
                    .collect::<Result<Vec<_>, _>>()?;
                let alt_lengths: Vec<usize> = cur.edge_alternatives.iter().map(Vec::len).collect();
                work.push(SubPatternTask::FinishPattern {
                    source: cur,
                    properties,
                    edge_count: cur.edges.len(),
                    alt_lengths,
                });
                push_sub_alt_branches(&cur.edge_alternatives, &mut work);
                push_sub_edges(&cur.edges, &mut work);
            }
            SubPatternTask::FinishEdge(edge) => {
                let target = patterns_out
                    .pop()
                    .ok_or(ComparePlanError::Pattern(PatternFault::Element))?;
                edges_out.push(build_sub_edge(edge, target));
            }
            SubPatternTask::FinishPattern {
                source,
                properties,
                edge_count,
                alt_lengths,
            } => {
                patterns_out.push(build_sub_pattern(
                    source,
                    properties,
                    edge_count,
                    &alt_lengths,
                    &mut edges_out,
                ));
            }
        }
    }
    patterns_out
        .pop()
        .ok_or(ComparePlanError::Pattern(PatternFault::Element))
}

/// Substitute parameters inside a non-compound leaf `WrittenValue`.
fn sub_value_leaf(
    value: &WrittenValue,
    env: &BoundParams<'_>,
) -> Result<WrittenValue, ComparePlanError> {
    match value {
        WrittenValue::Param(param) => Ok(match env.lookup(param)? {
            ParamValue::Text(word) => WrittenValue::Bytes(word.clone()),
            ParamValue::Number(num) => WrittenValue::Number(*num),
            ParamValue::TextList(items) => WrittenValue::ByteSet(WordSet::Literal(items.clone())),
            ParamValue::NumberList(items) => {
                WrittenValue::NumberSet(NumberSet::Literal(items.clone()))
            }
        }),
        WrittenValue::ByteSet(set) => Ok(WrittenValue::ByteSet(sub_word_set(set, env)?)),
        WrittenValue::NumberSet(set) => Ok(WrittenValue::NumberSet(sub_number_set(set, env)?)),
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

/// Pop the last `count` substituted values and push a `WrittenValue::Tuple`.
fn finish_tuple_value(results: &mut Vec<WrittenValue>, count: usize) {
    let start = results.len().saturating_sub(count);
    let items = results.drain(start..).collect();
    results.push(WrittenValue::Tuple(items));
}

/// Pop the last `count` substituted arguments and push a `WrittenValue::Call`.
fn finish_call_value(func: &WordText, results: &mut Vec<WrittenValue>, count: usize) {
    let start = results.len().saturating_sub(count);
    let args = results.drain(start..).collect();
    results.push(WrittenValue::Call(func.clone(), args));
}

/// Worklist step for iterative post-order `WrittenValue` substitution.
enum SubValueWork<'a> {
    /// Descend into a `WrittenValue` node.
    Visit(&'a WrittenValue),
    /// Combine the last `usize` substituted items into a `Tuple`.
    BuildTuple(usize),
    /// Combine the last `usize` substituted arguments into a `Call`.
    BuildCall(&'a WordText, usize),
    /// Combine the top two substituted operands into an `Add`.
    BuildAdd,
    /// Combine the top two substituted operands into a `Subtract`.
    BuildSubtract,
}

/// Substitute parameters inside one `WrittenValue`.
fn sub_value(
    value: &WrittenValue,
    env: &BoundParams<'_>,
) -> Result<WrittenValue, ComparePlanError> {
    let mut work = vec![SubValueWork::Visit(value)];
    let mut results = Vec::new();
    while let Some(step) = work.pop() {
        match step {
            SubValueWork::Visit(cur) => match cur {
                WrittenValue::Tuple(items) => {
                    work.push(SubValueWork::BuildTuple(items.len()));
                    work.extend(items.iter().rev().map(SubValueWork::Visit));
                }
                WrittenValue::Call(func, args) => {
                    work.push(SubValueWork::BuildCall(func, args.len()));
                    work.extend(args.iter().rev().map(SubValueWork::Visit));
                }
                WrittenValue::Add(lhs, rhs) => {
                    work.push(SubValueWork::BuildAdd);
                    work.push(SubValueWork::Visit(rhs));
                    work.push(SubValueWork::Visit(lhs));
                }
                WrittenValue::Subtract(lhs, rhs) => {
                    work.push(SubValueWork::BuildSubtract);
                    work.push(SubValueWork::Visit(rhs));
                    work.push(SubValueWork::Visit(lhs));
                }
                WrittenValue::Param(_)
                | WrittenValue::ByteSet(_)
                | WrittenValue::NumberSet(_)
                | WrittenValue::Path(_)
                | WrittenValue::Bytes(_)
                | WrittenValue::TupleSet(_)
                | WrittenValue::Number(_)
                | WrittenValue::Property(..) => results.push(sub_value_leaf(cur, env)?),
            },
            SubValueWork::BuildTuple(count) => finish_tuple_value(&mut results, count),
            SubValueWork::BuildCall(func, count) => finish_call_value(func, &mut results, count),
            SubValueWork::BuildAdd => {
                if let (Some(rhs), Some(lhs)) = (results.pop(), results.pop()) {
                    results.push(WrittenValue::Add(Box::new(lhs), Box::new(rhs)));
                }
            }
            SubValueWork::BuildSubtract => {
                if let (Some(rhs), Some(lhs)) = (results.pop(), results.pop()) {
                    results.push(WrittenValue::Subtract(Box::new(lhs), Box::new(rhs)));
                }
            }
        }
    }
    results.pop().ok_or(ComparePlanError::InvalidExpression)
}

/// Substitute parameters inside one `WrittenComparison`.
fn sub_comparison(
    comp: &WrittenComparison,
    env: &BoundParams<'_>,
) -> Result<WrittenComparison, ComparePlanError> {
    Ok(WrittenComparison {
        left: sub_value(&comp.left, env)?,
        operator: comp.operator.clone(),
        right: sub_value(&comp.right, env)?,
    })
}

/// Substitute parameters inside `WrittenOrBranches`.
fn sub_or_groups(
    groups: &[WrittenOrBranches],
    env: &BoundParams<'_>,
) -> Result<Vec<WrittenOrBranches>, ComparePlanError> {
    groups
        .iter()
        .map(|group| {
            let branches = group
                .0
                .iter()
                .map(|branch| {
                    branch
                        .iter()
                        .map(|comp| sub_comparison(comp, env))
                        .collect::<Result<Vec<_>, _>>()
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(WrittenOrBranches(branches))
        })
        .collect()
}

/// Substitute parameters inside one Stage-1 `WrittenClause`.
fn sub_match_clause(
    clause: &WrittenClause,
    env: &BoundParams<'_>,
) -> Result<WrittenClause, ComparePlanError> {
    Ok(WrittenClause {
        root: sub_pattern(&clause.root, env)?,
        emit: clause.emit.clone(),
        extent: clause.extent.clone(),
        conditions: clause
            .conditions
            .iter()
            .map(|comp| sub_comparison(comp, env))
            .collect::<Result<Vec<_>, _>>()?,
        or_groups: sub_or_groups(&clause.or_groups, env)?,
        suppression: clause.suppression.clone(),
    })
}

/// Substitute parameters inside one Stage-1 `WrittenExtractClause`.
fn sub_extract_clause(
    clause: &WrittenExtractClause,
    env: &BoundParams<'_>,
) -> Result<WrittenExtractClause, ComparePlanError> {
    let columns = clause
        .columns
        .iter()
        .map(|col| {
            Ok(WrittenExtractColumn {
                name: col.name.clone(),
                value: sub_value(&col.value, env)?,
            })
        })
        .collect::<Result<Vec<_>, ComparePlanError>>()?;
    Ok(WrittenExtractClause {
        root: sub_pattern(&clause.root, env)?,
        conditions: clause
            .conditions
            .iter()
            .map(|comp| sub_comparison(comp, env))
            .collect::<Result<Vec<_>, _>>()?,
        or_groups: sub_or_groups(&clause.or_groups, env)?,
        suppression: clause.suppression.clone(),
        relation: clause.relation.clone(),
        columns,
    })
}

/// Substitute parameters inside one Stage-2 `WrittenCompareClause`.
fn sub_compare_clause(
    clause: &WrittenCompareClause,
    env: &BoundParams<'_>,
) -> Result<WrittenCompareClause, ComparePlanError> {
    let emit_fields = clause
        .emit_fields
        .iter()
        .map(|field| {
            Ok(WrittenCompareEmitField {
                name: field.name.clone(),
                value: sub_value(&field.value, env)?,
            })
        })
        .collect::<Result<Vec<_>, ComparePlanError>>()?;
    Ok(WrittenCompareClause {
        bindings: clause.bindings.clone(),
        predicate: sub_opt_pred(&clause.predicate, env)?,
        emit_alias: clause.emit_alias.clone(),
        emit_column: clause.emit_column.clone(),
        emit_fields,
    })
}
