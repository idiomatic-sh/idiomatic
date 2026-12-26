//! Condition, disjunctive `or` group, and regex-target compilation.

use super::super::constants::{
    GLOB_ALT_CLOSE, GLOB_ALT_SEP, GLOB_GROUP_OPEN, GLOB_QMARK, GLOB_STAR, GLOB_STAR_STAR,
    GLOB_STAR_STAR_SLASH,
};
use super::super::types::{CompilerStr, CompilerString, OrGroupSplit};
use super::{classify, regex_opt};
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{
    CompiledCondition, CompiledOrGroup, CompiledTupleSet, ConditionRegex, FactRead,
};
use regex::bytes::Regex;
use rustc_hash::FxHashSet;
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, MatchCondition, MatchElement, MatchProperty, MatchValue, OrBranches,
    Series, StructuralMatch,
};
use ryo_table::table::types::Count;
use std::collections::BTreeSet;
use std::ops::ControlFlow;

pub(super) fn compile_or_groups(
    root: &StructuralMatch,
    groups: &[OrBranches],
    needs_cfg: &mut Flag,
) -> Result<OrGroupSplit, DirectCompileError> {
    let (mut fg, mut rg) = (Vec::new(), Vec::new());
    for g in groups {
        let mut brs = Vec::with_capacity(g.0.len());
        for b in &g.0 {
            let mut cb = Vec::with_capacity(b.len());
            for c in b {
                validate_cond_regex(root, c)?;
                if classify::has_group_win(&c.left) == Flag::Raised
                    || classify::has_group_win(&c.right) == Flag::Raised
                    || matches!(c.right, MatchValue::Path(_))
                {
                    return Err(DirectCompileError::InvalidRegex);
                }
                let cc = compile_cond(c)?;
                if cc.reads.iter().any(|r| {
                    r.property == SyntaxProperty::FlowPath
                        || classify::is_col(r.property) == Flag::Raised
                        || matches!(
                            r.property,
                            SyntaxProperty::DecorationTarget | SyntaxProperty::DecorationArguments
                        )
                }) {
                    return Err(DirectCompileError::InvalidRegex);
                }
                if cc
                    .reads
                    .iter()
                    .any(|r| classify::is_flow(r.property) == Flag::Raised)
                {
                    *needs_cfg = Flag::Raised;
                }
                cb.push(cc);
            }
            brs.push(cb.into_boxed_slice());
        }
        let fo = brs
            .iter()
            .all(|b| b.iter().all(|c| classify::is_file_only(&c.condition) == Flag::Raised));
        if fo {
            fg.push(CompiledOrGroup(brs.into_boxed_slice()));
        } else {
            rg.push(CompiledOrGroup(brs.into_boxed_slice()));
        }
    }
    Ok(OrGroupSplit {
        file_or_groups: fg,
        or_groups: rg,
    })
}

fn glob_pattern_to_regex(glob: CompilerStr<'_>) -> CompilerString {
    let raw = glob.0;
    let mut out = String::with_capacity(raw.len() * 2 + 2);
    out.push('^');
    let bytes = raw.as_bytes();
    let mut i = 0;
    let mut in_brace = 0_usize;
    while i < bytes.len() {
        match bytes[i] {
            b'*' => {
                if bytes.get(i + 1) == Some(&b'*') {
                    if bytes.get(i + 2) == Some(&b'/') {
                        out.push_str(GLOB_STAR_STAR_SLASH);
                        i += 3;
                    } else {
                        out.push_str(GLOB_STAR_STAR);
                        i += 2;
                    }
                } else {
                    out.push_str(GLOB_STAR);
                    i += 1;
                }
            }
            b'?' => {
                out.push_str(GLOB_QMARK);
                i += 1;
            }
            b'{' => {
                in_brace += 1;
                out.push_str(GLOB_GROUP_OPEN);
                i += 1;
            }
            b',' if in_brace > 0 => {
                out.push('|');
                i += 1;
            }
            b'}' if in_brace > 0 => {
                in_brace -= 1;
                out.push(')');
                i += 1;
            }
            b'[' => {
                out.push('[');
                i += 1;
                if bytes.get(i) == Some(&b'!') {
                    out.push('^');
                    i += 1;
                }
                while i < bytes.len() && bytes[i] != b']' {
                    if let Some(ch) = raw[i..].chars().next() {
                        out.push(ch);
                        i += ch.len_utf8();
                    } else {
                        break;
                    }
                }
                if i < bytes.len() {
                    out.push(']');
                    i += 1;
                }
            }
            _ => {
                if let Some(ch) = raw[i..].chars().next() {
                    if matches!(
                        ch,
                        '.' | '+' | '(' | ')' | '|' | '^' | '$' | '\\' | '{' | '}' | ']'
                    ) {
                        out.push('\\');
                    }
                    out.push(ch);
                    i += ch.len_utf8();
                } else {
                    break;
                }
            }
        }
    }
    out.push('$');
    CompilerString(out)
}

fn collect_series_reads(
    s: &Series,
    out: &mut BTreeSet<FactRead>,
    expr_patterns: &mut Vec<CompilerString>,
) {
    match s {
        Series::Column(slot, property) => drop(out.insert(FactRead {
            slot: *slot,
            property: *property,
        })),
        Series::Difference(a, b) | Series::PriorMax(a, b) => {
            collect_series_reads(a, out, expr_patterns);
            collect_series_reads(b, out, expr_patterns);
        }
        Series::Value(expr) => collect_val_reads(expr, out, expr_patterns),
        Series::Start(_) => {}
    }
}

fn collect_val_reads(
    v: &MatchValue,
    reads: &mut BTreeSet<FactRead>,
    expr_patterns: &mut Vec<CompilerString>,
) {
    match v {
        MatchValue::Read(slot, MatchProperty::Fact(property)) => {
            reads.extend([FactRead {
                slot: *slot,
                property: *property,
            }]);
        }
        MatchValue::Maximum(s) | MatchValue::DistinctCount(s) => {
            collect_series_reads(s, reads, expr_patterns);
        }
        MatchValue::CountMatches(inner, pat) | MatchValue::DistinctMatches(inner, pat) => {
            expr_patterns.push(CompilerString(pat.as_ref().to_owned()));
            collect_val_reads(inner, reads, expr_patterns);
        }
        MatchValue::Tuple(items) => {
            for item in items {
                collect_val_reads(item, reads, expr_patterns);
            }
        }
        MatchValue::StripPrefix(i, _)
        | MatchValue::StripSuffix(i, _)
        | MatchValue::Lower(i)
        | MatchValue::NaturalKey(i)
        | MatchValue::CharLen(i)
        | MatchValue::FirstInFile(i)
        | MatchValue::PrevInFile(i)
        | MatchValue::PriorCountInFile(i)
        | MatchValue::CountInFile(i) => collect_val_reads(i, reads, expr_patterns),
        MatchValue::Concat(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
            collect_val_reads(a, reads, expr_patterns);
            collect_val_reads(b, reads, expr_patterns);
        }
        _ => {}
    }
}

pub(super) fn compile_cond(c: &MatchCondition) -> Result<CompiledCondition, DirectCompileError> {
    let regex = if matches!(c.comparison, Comparison::Matches | Comparison::Excludes) {
        let MatchValue::Bytes(p) = &c.right else {
            return Err(DirectCompileError::InvalidRegex);
        };
        ConditionRegex::Pattern(Box::new(regex_opt::compile_compiled_regex(CompilerStr(
            p.as_ref(),
        ))?))
    } else if matches!(c.comparison, Comparison::Glob | Comparison::NotGlob) {
        let pattern = match &c.right {
            MatchValue::Bytes(p) => glob_pattern_to_regex(CompilerStr(p.as_ref())),
            MatchValue::ByteSet(ps) => {
                let mut combined = String::from(GLOB_GROUP_OPEN);
                for (idx, p) in ps.iter().enumerate() {
                    if idx > 0 {
                        combined.push_str(GLOB_ALT_SEP);
                    }
                    combined.push_str(&glob_pattern_to_regex(CompilerStr(p.as_ref())).0);
                }
                combined.push_str(GLOB_ALT_CLOSE);
                CompilerString(combined)
            }
            _ => return Err(DirectCompileError::InvalidRegex),
        };
        ConditionRegex::Pattern(Box::new(regex_opt::compile_compiled_regex(CompilerStr(
            &pattern.0,
        ))?))
    } else {
        ConditionRegex::None
    };
    let mut reads = BTreeSet::new();
    let mut expr_patterns = Vec::new();
    collect_val_reads(&c.left, &mut reads, &mut expr_patterns);
    collect_val_reads(&c.right, &mut reads, &mut expr_patterns);
    let expr_regexes = expr_patterns
        .iter()
        .map(|p| {
            Regex::new(&p.0)
                .map(|regex| CompiledRegex::Full { regex, min_len: 0 })
                .map_err(|_| DirectCompileError::InvalidRegex)
        })
        .collect::<Result<Vec<_>, _>>()?
        .into_boxed_slice();
    let tuple_set = if matches!(c.comparison, Comparison::In | Comparison::NotIn)
        && let MatchValue::TupleSet(rows) = &c.right
    {
        let mut set = FxHashSet::default();
        for row in rows {
            let mut buf = Vec::new();
            for col in row {
                let bytes = col.as_ref().as_bytes();
                let len = u32::try_from(bytes.len()).map_err(|_| DirectCompileError::InvalidRegex)?;
                buf.push(0x01_u8);
                buf.extend_from_slice(&len.to_le_bytes());
                buf.extend_from_slice(bytes);
            }
            set.extend([buf.into_boxed_slice()]);
        }
        CompiledTupleSet::Indexed(Box::new(set))
    } else {
        CompiledTupleSet::None
    };
    Ok(CompiledCondition {
        condition: c.clone(),
        regex,
        tuple_set,
        expr_regexes,
        reads: reads.into_iter().collect(),
    })
}

fn find_slot_element(s: &StructuralMatch, sl: Count) -> ControlFlow<MatchElement> {
    if s.capture
        == if sl == Count(0) {
            CaptureMode::Project
        } else {
            CaptureMode::Operand(sl)
        }
    {
        return ControlFlow::Break(s.element);
    }
    s.edges.iter().try_for_each(|e| find_slot_element(&e.target, sl))
}

fn is_regex_target_allowed(root: &StructuralMatch, mut val: &MatchValue) -> Flag {
    while let MatchValue::Lower(inner)
    | MatchValue::NaturalKey(inner)
    | MatchValue::FirstInFile(inner)
    | MatchValue::PrevInFile(inner) = val
    {
        val = inner;
    }
    let ok = matches!(
        val,
        MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::Read(
                _,
                MatchProperty::File
                    | MatchProperty::FileModule
                    | MatchProperty::Fact(
                        SyntaxProperty::StringDecoded
                            | SyntaxProperty::StaticName
                            | SyntaxProperty::QualifiedName
                            | SyntaxProperty::BindingTarget
                            | SyntaxProperty::PatternFlags
                            | SyntaxProperty::PatternCharacter
                            | SyntaxProperty::DecorationItem
                            | SyntaxProperty::DecorationTarget
                            | SyntaxProperty::NumericDigits
                            | SyntaxProperty::NumericSuffix
                    )
            )
    ) || matches!(
        val,
        MatchValue::Read(s, MatchProperty::Text)
            if matches!(
                find_slot_element(root, *s),
                ControlFlow::Break(MatchElement::Token | MatchElement::Line | MatchElement::File)
            )
    );
    if ok { Flag::Raised } else { Flag::Lowered }
}

fn val_has_bad_count_matches(root: &StructuralMatch, v: &MatchValue) -> Flag {
    match v {
        MatchValue::CountMatches(inner, _) | MatchValue::DistinctMatches(inner, _) => {
            if is_regex_target_allowed(root, inner) == Flag::Lowered {
                Flag::Raised
            } else {
                val_has_bad_count_matches(root, inner)
            }
        }
        MatchValue::Tuple(items) => {
            if items
                .iter()
                .any(|it| val_has_bad_count_matches(root, it) == Flag::Raised)
            {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        MatchValue::Maximum(Series::Value(i)) | MatchValue::DistinctCount(Series::Value(i)) => {
            val_has_bad_count_matches(root, i)
        }
        MatchValue::StripPrefix(i, _)
        | MatchValue::StripSuffix(i, _)
        | MatchValue::Lower(i)
        | MatchValue::NaturalKey(i)
        | MatchValue::CharLen(i)
        | MatchValue::FirstInFile(i)
        | MatchValue::PrevInFile(i)
        | MatchValue::PriorCountInFile(i)
        | MatchValue::CountInFile(i) => val_has_bad_count_matches(root, i),
        MatchValue::Concat(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
            if val_has_bad_count_matches(root, a) == Flag::Raised {
                Flag::Raised
            } else {
                val_has_bad_count_matches(root, b)
            }
        }
        _ => Flag::Lowered,
    }
}

pub(super) fn validate_cond_regex(
    root: &StructuralMatch,
    c: &MatchCondition,
) -> Result<(), DirectCompileError> {
    if matches!(c.comparison, Comparison::Matches | Comparison::Excludes)
        && is_regex_target_allowed(root, &c.left) == Flag::Lowered
    {
        return Err(DirectCompileError::InvalidRegex);
    }
    if val_has_bad_count_matches(root, &c.left) == Flag::Raised
        || val_has_bad_count_matches(root, &c.right) == Flag::Raised
    {
        Err(DirectCompileError::InvalidRegex)
    } else {
        Ok(())
    }
}

fn val_touches_cols(v: &MatchValue, cols: &BTreeSet<Count>) -> Flag {
    match v {
        MatchValue::Read(s, _)
        | MatchValue::LeadingGap(s)
        | MatchValue::TrailingGap(s)
        | MatchValue::AncestorCount(s, _)
        | MatchValue::ChildCount(s, _) => {
            if cols.contains(s) { Flag::Raised } else { Flag::Lowered }
        }
        MatchValue::Between(a, b) => {
            if cols.contains(a) || cols.contains(b) {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        MatchValue::Maximum(Series::Value(i)) | MatchValue::DistinctCount(Series::Value(i)) => {
            val_touches_cols(i, cols)
        }
        MatchValue::StripPrefix(i, _)
        | MatchValue::StripSuffix(i, _)
        | MatchValue::Lower(i)
        | MatchValue::NaturalKey(i)
        | MatchValue::CharLen(i)
        | MatchValue::CountMatches(i, _)
        | MatchValue::DistinctMatches(i, _)
        | MatchValue::FirstInFile(i)
        | MatchValue::PrevInFile(i)
        | MatchValue::PriorCountInFile(i)
        | MatchValue::CountInFile(i) => val_touches_cols(i, cols),
        MatchValue::Tuple(items) => {
            if items
                .iter()
                .any(|it| val_touches_cols(it, cols) == Flag::Raised)
            {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        MatchValue::Concat(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
            if val_touches_cols(a, cols) == Flag::Raised {
                Flag::Raised
            } else {
                val_touches_cols(b, cols)
            }
        }
        _ => Flag::Lowered,
    }
}

pub(super) fn cond_stage(c: &CompiledCondition, cols: &BTreeSet<Count>) -> Count {
    if classify::has_win(&c.condition.left) == Flag::Raised
        || classify::has_win(&c.condition.right) == Flag::Raised
    {
        return Count(6);
    }
    if c.reads
        .iter()
        .any(|r| classify::is_flow(r.property) == Flag::Raised)
    {
        return Count(5);
    }
    if c.reads
        .iter()
        .any(|r| classify::is_col(r.property) == Flag::Raised)
    {
        return Count(3);
    }
    let hit = !cols.is_empty()
        && (val_touches_cols(&c.condition.left, cols) == Flag::Raised
            || val_touches_cols(&c.condition.right, cols) == Flag::Raised);
    if hit {
        Count(4)
    } else if c.reads.is_empty() {
        Count(0)
    } else {
        Count(2)
    }
}
