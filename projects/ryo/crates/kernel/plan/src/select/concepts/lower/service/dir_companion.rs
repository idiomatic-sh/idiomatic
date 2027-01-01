//! Lowering of directory-glob companion file presence/absence checks onto the built-in `files` relation.

use super::super::types::{DirExprStep, IndexedPrefix, PathPart};
use super::{clause, graph};
use crate::query_builder::schema::{
    ColumnName, CompareBindingSpec, CompareClauseSpec, CompareEmitAnchorSpec, CompareEmitFieldSpec,
    ComparePredSpec, CompareValueExpr, CompareWitnessSpec, QueryRelationName,
};
use crate::query_builder::types::{
    CaptureName, FactComparison, FactExpr, FactProperty, FileFlagFilter, GlobPattern, LiteralText,
    SelectorLanguage, SetMembership, SuppressionPolicy,
};
use crate::select::constants::{
    ALIAS_FILE, ALIAS_HAS_PREFIX, ALIAS_NO_PREFIX, COL_LINES, COL_PATH, DIR_PREFIX_REGEX,
    DIR_WILD_FILE, EMPTY_LITERAL, PATH_SEP, REL_FILES, ROOT_CAPTURE,
};
use crate::select::errors::ArenaLowerError;
use crate::select::types::{
    BuilderFault, EmitField, EmitTarget, EmitValue, NodeVar, Selector, Stage, VarBinding,
};
use ryo_relations::table::types::Count;
use std::mem;

/// Concatenate two typed borrowed path segments into a `LiteralText`.
fn concat_literal(left: PathPart<'_>, right: PathPart<'_>) -> LiteralText {
    let mut buf = String::with_capacity(left.0.len() + right.0.len());
    buf.push_str(left.0);
    buf.push_str(right.0);
    LiteralText::from(buf)
}

/// Build one full anchor glob literal by joining directory `glob` with `anchor_suffix`.
fn dir_anchor_glob(glob: &GlobPattern, anchor_suffix: PathPart<'_>) -> LiteralText {
    let raw = glob.as_ref();
    let trimmed = match raw.strip_suffix(PATH_SEP) {
        Some(prefix) => prefix,
        None => raw,
    };
    let mut buf = String::with_capacity(trimmed.len() + PATH_SEP.len() + anchor_suffix.0.len());
    buf.push_str(trimmed);
    buf.push_str(PATH_SEP);
    buf.push_str(anchor_suffix.0);
    LiteralText::from(buf)
}

/// Build a `f.path <comparison> <rhs>` relational predicate over the built-in `files` relation.
fn file_path_cmp(comparison: FactComparison, right: CompareValueExpr) -> ComparePredSpec {
    ComparePredSpec::Compare {
        left: CompareValueExpr::Column {
            alias: CaptureName::from(ALIAS_FILE),
            column: ColumnName::from(COL_PATH),
        },
        comparison,
        right,
    }
}

/// Conjoin a non-empty disjunction of `f.path <comparison> <lit>` predicates onto `predicate`.
fn conjoin_disjunctive_path_affixes(
    predicate: ComparePredSpec,
    comparison: FactComparison,
    affixes: Vec<LiteralText>,
) -> ComparePredSpec {
    let mut iter = affixes
        .into_iter()
        .map(|lit| file_path_cmp(comparison, CompareValueExpr::Text(lit)));
    let Some(first) = iter.next() else {
        return predicate;
    };
    let disj = iter.fold(first, |acc, next| {
        ComparePredSpec::Or(Box::new(acc), Box::new(next))
    });
    ComparePredSpec::And(Box::new(predicate), Box::new(disj))
}

/// Build one companion-file `Exists` or `NotExists` predicate over the built-in `files` relation.
fn companion_predicate(
    prefix: IndexedPrefix,
    idx: Count,
    filename: &LiteralText,
    required: SetMembership,
) -> ComparePredSpec {
    let alias = graph::indexed_label(prefix, idx);
    let dir_prefix = CompareValueExpr::Capture(
        Box::new(CompareValueExpr::Column {
            alias: CaptureName::from(ALIAS_FILE),
            column: ColumnName::from(COL_PATH),
        }),
        DIR_PREFIX_REGEX.into(),
    );
    let expected = CompareValueExpr::Concat(
        Box::new(dir_prefix),
        Box::new(CompareValueExpr::Text(concat_literal(
            PathPart(PATH_SEP),
            PathPart(filename.as_ref()),
        ))),
    );
    let binding = CompareBindingSpec {
        alias: alias.clone(),
        relation: QueryRelationName::from(REL_FILES),
    };
    let eq = Box::new(ComparePredSpec::Compare {
        left: CompareValueExpr::Column {
            alias,
            column: ColumnName::from(COL_PATH),
        },
        comparison: FactComparison::Equal,
        right: expected,
    });
    match required {
        SetMembership::In => ComparePredSpec::Exists {
            binding,
            predicate: eq,
        },
        SetMembership::NotIn => ComparePredSpec::NotExists {
            binding,
            predicate: eq,
        },
    }
}

/// Resolve a root-scoped `FactProperty` against the built-in `files` relation (`path` / `lines`).
fn lower_dir_root_property(property: FactProperty) -> Result<CompareValueExpr, ArenaLowerError> {
    match property {
        FactProperty::File => Ok(CompareValueExpr::Column {
            alias: CaptureName::from(ALIAS_FILE),
            column: ColumnName::from(COL_PATH),
        }),
        FactProperty::FileLines => Ok(CompareValueExpr::Column {
            alias: CaptureName::from(ALIAS_FILE),
            column: ColumnName::from(COL_LINES),
        }),
        FactProperty::Fact(_)
        | FactProperty::FileExecutable
        | FactProperty::FileModule
        | FactProperty::FileReadable
        | FactProperty::Text
        | FactProperty::Op
        | FactProperty::FieldIndex
        | FactProperty::Start
        | FactProperty::End
        | FactProperty::Line
        | FactProperty::EndLine
        | FactProperty::Column => Err(ArenaLowerError::InvalidStagePredicate),
    }
}

/// Iteratively lower a `FactExpr` payload expression over the built-in `files` relation.
fn lower_dir_expr(
    root: FactExpr,
    root_binding: VarBinding,
) -> Result<CompareValueExpr, ArenaLowerError> {
    let root_default = CaptureName::from(ROOT_CAPTURE);
    let root_var_cap = graph::format_var_capture(NodeVar::root());
    let bound_cap = match root_binding {
        VarBinding::Bound(var) => Some(graph::format_var_capture(var)),
        VarBinding::Unbound => None,
    };
    let mut work = vec![DirExprStep::Visit(root)];
    let mut out: Vec<CompareValueExpr> = Vec::with_capacity(4_usize);
    let empty_lit = || LiteralText::from(EMPTY_LITERAL);
    let take_expr = |slot: &mut FactExpr| mem::replace(slot, FactExpr::Text(empty_lit()));
    while let Some(step) = work.pop() {
        match step {
            DirExprStep::Visit(mut expr) => match &mut expr {
                FactExpr::Text(lit) => {
                    out.push(CompareValueExpr::Text(mem::replace(lit, empty_lit())));
                }
                FactExpr::Number(num) => out.push(CompareValueExpr::Number(*num)),
                FactExpr::Read(cap, prop) => {
                    let is_root = *cap == root_default
                        || *cap == root_var_cap
                        || bound_cap.as_ref().is_some_and(|b| b == cap);
                    if !is_root {
                        return Err(ArenaLowerError::InvalidStagePredicate);
                    }
                    let col = match prop {
                        FactProperty::File => COL_PATH,
                        FactProperty::FileLines => COL_LINES,
                        FactProperty::Fact(_)
                        | FactProperty::FileExecutable
                        | FactProperty::FileModule
                        | FactProperty::FileReadable
                        | FactProperty::Text
                        | FactProperty::Op
                        | FactProperty::FieldIndex
                        | FactProperty::Start
                        | FactProperty::End
                        | FactProperty::Line
                        | FactProperty::EndLine
                        | FactProperty::Column => {
                            return Err(ArenaLowerError::InvalidStagePredicate);
                        }
                    };
                    out.push(CompareValueExpr::Column {
                        alias: CaptureName::from(ALIAS_FILE),
                        column: ColumnName::from(col),
                    });
                }
                FactExpr::Lower(inner) => {
                    work.push(DirExprStep::Lower);
                    work.push(DirExprStep::Visit(take_expr(inner.as_mut())));
                }
                FactExpr::StripPrefix(inner, prefix) => {
                    work.push(DirExprStep::StripPrefix(mem::replace(prefix, empty_lit())));
                    work.push(DirExprStep::Visit(take_expr(inner.as_mut())));
                }
                FactExpr::StripSuffix(inner, suffix) => {
                    work.push(DirExprStep::StripSuffix(mem::replace(suffix, empty_lit())));
                    work.push(DirExprStep::Visit(take_expr(inner.as_mut())));
                }
                FactExpr::CharLen(inner) => {
                    work.push(DirExprStep::CharLen);
                    work.push(DirExprStep::Visit(take_expr(inner.as_mut())));
                }
                FactExpr::NaturalKey(inner) => {
                    work.push(DirExprStep::NaturalKey);
                    work.push(DirExprStep::Visit(take_expr(inner.as_mut())));
                }
                FactExpr::Concat(lhs, rhs) => {
                    work.push(DirExprStep::Concat);
                    work.push(DirExprStep::Visit(take_expr(rhs.as_mut())));
                    work.push(DirExprStep::Visit(take_expr(lhs.as_mut())));
                }
                FactExpr::Add(lhs, rhs) => {
                    work.push(DirExprStep::Add);
                    work.push(DirExprStep::Visit(take_expr(rhs.as_mut())));
                    work.push(DirExprStep::Visit(take_expr(lhs.as_mut())));
                }
                FactExpr::Subtract(lhs, rhs) => {
                    work.push(DirExprStep::Subtract);
                    work.push(DirExprStep::Visit(take_expr(rhs.as_mut())));
                    work.push(DirExprStep::Visit(take_expr(lhs.as_mut())));
                }
                FactExpr::TextSet(_)
                | FactExpr::Tuple(_)
                | FactExpr::TupleSet(_)
                | FactExpr::Between(_, _)
                | FactExpr::LeadingGap(_)
                | FactExpr::TrailingGap(_)
                | FactExpr::AncestorCount(_, _)
                | FactExpr::ChildCount(_, _)
                | FactExpr::Path(_)
                | FactExpr::CountMatches(_, _)
                | FactExpr::DistinctMatches(_, _)
                | FactExpr::FirstInFile(_)
                | FactExpr::PrevInFile(_)
                | FactExpr::PriorCountInFile(_)
                | FactExpr::CountInFile(_)
                | FactExpr::Maximum(_)
                | FactExpr::DistinctCount(_) => return Err(ArenaLowerError::InvalidStagePredicate),
            },
            DirExprStep::Lower => {
                let inner = out.pop().ok_or(ArenaLowerError::InvalidStagePredicate)?;
                out.push(CompareValueExpr::Lower(Box::new(inner)));
            }
            DirExprStep::StripPrefix(prefix) => {
                let inner = out.pop().ok_or(ArenaLowerError::InvalidStagePredicate)?;
                out.push(CompareValueExpr::StripPrefix(Box::new(inner), prefix));
            }
            DirExprStep::StripSuffix(suffix) => {
                let inner = out.pop().ok_or(ArenaLowerError::InvalidStagePredicate)?;
                out.push(CompareValueExpr::StripSuffix(Box::new(inner), suffix));
            }
            DirExprStep::CharLen => {
                let inner = out.pop().ok_or(ArenaLowerError::InvalidStagePredicate)?;
                out.push(CompareValueExpr::CharLen(Box::new(inner)));
            }
            DirExprStep::NaturalKey => {
                let inner = out.pop().ok_or(ArenaLowerError::InvalidStagePredicate)?;
                out.push(CompareValueExpr::NaturalKey(Box::new(inner)));
            }
            DirExprStep::Concat => {
                let rhs = out.pop().ok_or(ArenaLowerError::InvalidStagePredicate)?;
                let lhs = out.pop().ok_or(ArenaLowerError::InvalidStagePredicate)?;
                out.push(CompareValueExpr::Concat(Box::new(lhs), Box::new(rhs)));
            }
            DirExprStep::Add => {
                let rhs = out.pop().ok_or(ArenaLowerError::InvalidStagePredicate)?;
                let lhs = out.pop().ok_or(ArenaLowerError::InvalidStagePredicate)?;
                out.push(CompareValueExpr::Add(Box::new(lhs), Box::new(rhs)));
            }
            DirExprStep::Subtract => {
                let rhs = out.pop().ok_or(ArenaLowerError::InvalidStagePredicate)?;
                let lhs = out.pop().ok_or(ArenaLowerError::InvalidStagePredicate)?;
                out.push(CompareValueExpr::Subtract(Box::new(lhs), Box::new(rhs)));
            }
        }
    }
    match out.pop() {
        Some(result) if out.is_empty() => Ok(result),
        Some(_) | None => Err(ArenaLowerError::InvalidStagePredicate),
    }
}

/// Lower payload fields attached to a directory-companion selector, failing loudly on unsupported fields.
fn lower_dir_payloads(
    payloads: Vec<EmitField>,
    root_binding: VarBinding,
) -> Result<Vec<CompareEmitFieldSpec>, ArenaLowerError> {
    payloads
        .into_iter()
        .map(|field| {
            let expr = match field.value {
                EmitValue::Prop(prop) => {
                    if prop.var != NodeVar::root()
                        && !matches!(root_binding, VarBinding::Bound(bound) if bound == prop.var)
                    {
                        return Err(ArenaLowerError::InvalidStagePredicate);
                    }
                    lower_dir_root_property(prop.property.into_fact())?
                }
                EmitValue::Expr(expr) => lower_dir_expr(expr.inner, root_binding)?,
            };
            Ok(CompareEmitFieldSpec {
                name: field.name,
                expr,
            })
        })
        .collect()
}

/// Lower one directory-glob companion file check into a `CompareClauseSpec` over the built-in `files` relation.
pub(super) fn lower_dir_companion_compare(
    mut selector: Selector,
    fallback_suppression: &SuppressionPolicy,
) -> Result<CompareClauseSpec, ArenaLowerError> {
    match selector.fault {
        BuilderFault::Clear => {}
        BuilderFault::OrderedTextModifier => {
            return Err(ArenaLowerError::OrderedTextModifierForbidden);
        }
        BuilderFault::NestedBranchLanguage => {
            return Err(ArenaLowerError::NestedBranchLanguageForbidden);
        }
        BuilderFault::NestedBranchFileFilter => {
            return Err(ArenaLowerError::NestedBranchFileFilterForbidden);
        }
        BuilderFault::NestedBranchLineScope => {
            return Err(ArenaLowerError::NestedBranchLineScopeForbidden);
        }
        BuilderFault::VarOverflow => {
            return Err(ArenaLowerError::BudgetExceeded);
        }
    }
    let arm_suppress = mem::replace(&mut selector.suppression, SuppressionPolicy::None);
    let effective_suppress = clause::resolve_suppression(arm_suppress, fallback_suppression);
    if effective_suppress != SuppressionPolicy::None {
        return Err(ArenaLowerError::UnsupportedDirectorySuppression);
    }
    if selector.language != SelectorLanguage::Default {
        return Err(ArenaLowerError::UnsupportedDirectoryLanguage);
    }
    if selector.emit_target != EmitTarget::Root {
        return Err(ArenaLowerError::UnsupportedDirectoryEmitTarget);
    }
    if selector.stage != Stage::GlobOnly
        || selector.files.executable != FileFlagFilter::Any
        || selector.files.readable != FileFlagFilter::Any
        || !selector.files.module_globs.is_empty()
        || !selector.arena.edges.is_empty()
        || !selector.conditions.is_empty()
        || !selector.or_groups.is_empty()
    {
        return Err(ArenaLowerError::InvalidStagePredicate);
    }
    let Some(root) = selector.arena.nodes.first() else {
        return Err(ArenaLowerError::InvalidArena);
    };
    if !root.auto_tests.is_empty()
        || !root.file_tests.is_empty()
        || !root.line_tests.is_empty()
        || !root.joins.is_empty()
        || !root.conds.is_empty()
    {
        return Err(ArenaLowerError::InvalidStagePredicate);
    }
    let root_binding = root.binding;
    let compare_fields = lower_dir_payloads(selector.payload_fields, root_binding)?;
    let mut has_iter = selector.dir_has_files.iter();
    let anchor_suffix = match has_iter.next() {
        Some(first_has) => PathPart(first_has.as_ref()),
        None => PathPart(DIR_WILD_FILE),
    };
    let glob_patterns: Vec<LiteralText> = selector
        .files
        .path_globs
        .iter()
        .map(|glob| dir_anchor_glob(glob, anchor_suffix))
        .collect();
    let mut predicate = match glob_patterns.as_slice() {
        [] => return Err(ArenaLowerError::InvalidStagePredicate),
        [single] => file_path_cmp(FactComparison::Glob, CompareValueExpr::Text(single.clone())),
        many => file_path_cmp(
            FactComparison::Glob,
            CompareValueExpr::TextSet(many.to_vec()),
        ),
    };
    predicate = selector
        .files
        .exclude_path_globs
        .into_iter()
        .fold(predicate, |acc, excl| {
            ComparePredSpec::And(
                Box::new(acc),
                Box::new(file_path_cmp(
                    FactComparison::NotGlob,
                    CompareValueExpr::Text(LiteralText::from(excl.as_ref())),
                )),
            )
        });
    predicate = selector
        .files
        .path_matches
        .into_iter()
        .fold(predicate, |acc, pat| {
            ComparePredSpec::And(
                Box::new(acc),
                Box::new(file_path_cmp(
                    FactComparison::Matches,
                    CompareValueExpr::Text(LiteralText::from(pat.as_ref())),
                )),
            )
        });
    predicate = selector
        .files
        .path_excludes
        .into_iter()
        .fold(predicate, |acc, pat| {
            ComparePredSpec::And(
                Box::new(acc),
                Box::new(file_path_cmp(
                    FactComparison::Excludes,
                    CompareValueExpr::Text(LiteralText::from(pat.as_ref())),
                )),
            )
        });
    predicate = conjoin_disjunctive_path_affixes(
        predicate,
        FactComparison::StartsWith,
        selector.files.path_prefixes,
    );
    predicate = conjoin_disjunctive_path_affixes(
        predicate,
        FactComparison::EndsWith,
        selector.files.path_suffixes,
    );
    predicate = has_iter
        .enumerate()
        .fold(predicate, |acc, (idx, required)| {
            ComparePredSpec::And(
                Box::new(acc),
                Box::new(companion_predicate(
                    IndexedPrefix(ALIAS_HAS_PREFIX),
                    Count(idx),
                    required,
                    SetMembership::In,
                )),
            )
        });
    predicate =
        selector
            .dir_no_files
            .iter()
            .enumerate()
            .fold(predicate, |acc, (idx, forbidden)| {
                ComparePredSpec::And(
                    Box::new(acc),
                    Box::new(companion_predicate(
                        IndexedPrefix(ALIAS_NO_PREFIX),
                        Count(idx),
                        forbidden,
                        SetMembership::NotIn,
                    )),
                )
            });
    Ok(CompareClauseSpec {
        compare_bindings: vec![CompareBindingSpec {
            alias: CaptureName::from(ALIAS_FILE),
            relation: QueryRelationName::from(REL_FILES),
        }],
        compare_predicate: predicate,
        compare_anchor: CompareEmitAnchorSpec {
            alias: CaptureName::from(ALIAS_FILE),
            column: ColumnName::from(COL_PATH),
        },
        compare_witness: CompareWitnessSpec::Absent,
        compare_fields,
    })
}
