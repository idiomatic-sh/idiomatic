//! Structural shape lowering, edge validation, and edge execution ordering.

use super::screening::{
    compile_capture_pattern, compile_compiled_regex, compile_pos_regex, screen_words,
};
use super::{ShapeCtx, bind_seal, flag, pos_seal};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{
    ByteSet, CapturePattern, CompiledEdge, CompiledFactConst, CompiledFactTest, CompiledRegex,
    CompiledShape, EdgeId, LineExact, OpSpellingFilter,
};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, TokenSelection};
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgeKey, MatchElement, MatchProperty, Navigation, StructuralFactValue,
    StructuralMatch, StructuralTest,
};
use ryo_table::table::types::Count;
use std::collections::BTreeSet;

pub(super) fn compile_shape(
    shape: &StructuralMatch,
    ctx: &mut ShapeCtx<'_>,
    pos: Flag,
    scr_re: Flag,
) -> Result<CompiledShape, DirectCompileError> {
    if shape.element != MatchElement::Node {
        ctx.needs_tokens = Flag::Raised;
    }
    for &k in &shape.kinds {
        ctx.max_kind.0 = ctx.max_kind.0.max(usize::from(u16::from(k)) + 1);
    }
    let (mut tags, mut op_s, mut ex_op, mut src_in, mut ex_src) = (
        Vec::new(),
        OpSpellingFilter::Any,
        Vec::new(),
        Vec::new(),
        Vec::new(),
    );
    let (mut matches, mut excludes, mut needles, mut lh, mut le, mut cap_p, mut fact_tests) = (
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Flag::Lowered,
        LineExact::Any,
        CapturePattern::Whole,
        Vec::new(),
    );
    for t in &shape.tests {
        match t {
            StructuralTest::Tag(ts) => {
                if ts.is_empty() {
                    return Err(DirectCompileError::InvalidRegex);
                }
                if tags.is_empty() {
                    tags = ts.clone();
                } else {
                    tags.retain(|k| ts.contains(k));
                }
            }
            StructuralTest::OpSpelling(ws) => {
                let next: ByteSet = ws.iter().map(|w| w.as_ref().as_bytes().into()).collect();
                op_s = match op_s {
                    OpSpellingFilter::Impossible => OpSpellingFilter::Impossible,
                    OpSpellingFilter::Any if next.is_empty() => OpSpellingFilter::Impossible,
                    OpSpellingFilter::Any => OpSpellingFilter::OneOf(next.clone()),
                    OpSpellingFilter::OneOf(p) => {
                        let i: ByteSet = p
                            .into_vec()
                            .into_iter()
                            .filter(|b| next.contains(b))
                            .collect();
                        if i.is_empty() {
                            OpSpellingFilter::Impossible
                        } else {
                            OpSpellingFilter::OneOf(i)
                        }
                    }
                };
                if pos == Flag::Raised {
                    screen_words(&next, &mut ctx.pack.needles, &mut ctx.literal_groups);
                }
            }
            StructuralTest::ExcludeOpSpelling(ws) => {
                ex_op.extend(ws.iter().map(|w| w.as_ref().as_bytes().into()))
            }
            StructuralTest::Source(w) => {
                let set: ByteSet = Box::new([w.as_ref().as_bytes().into()]);
                if pos == Flag::Raised {
                    screen_words(&set, &mut ctx.pack.needles, &mut ctx.literal_groups);
                }
                src_in.push(set);
            }
            StructuralTest::SourceOneOf(ws) => {
                let set: ByteSet = ws.iter().map(|w| w.as_ref().as_bytes().into()).collect();
                if pos == Flag::Raised {
                    screen_words(&set, &mut ctx.pack.needles, &mut ctx.literal_groups);
                }
                src_in.push(set);
            }
            StructuralTest::ExcludeSourceOneOf(ws) => {
                ex_src.extend(ws.iter().map(|w| w.as_ref().as_bytes().into()))
            }
            StructuralTest::StartsWith(w) => {
                let bytes: Box<[u8]> = w.as_ref().as_bytes().into();
                if pos == Flag::Raised {
                    let set: ByteSet = Box::new([bytes.clone()]);
                    screen_words(&set, &mut ctx.pack.needles, &mut ctx.literal_groups);
                }
                matches.push(CompiledRegex::StartsWith(bytes));
            }
            StructuralTest::NotStartsWith(w) => {
                excludes.push(CompiledRegex::StartsWith(w.as_ref().as_bytes().into()));
            }
            StructuralTest::EndsWith(w) => {
                let bytes: Box<[u8]> = w.as_ref().as_bytes().into();
                if pos == Flag::Raised {
                    let set: ByteSet = Box::new([bytes.clone()]);
                    screen_words(&set, &mut ctx.pack.needles, &mut ctx.literal_groups);
                }
                matches.push(CompiledRegex::EndsWith(bytes));
            }
            StructuralTest::NotEndsWith(w) => {
                excludes.push(CompiledRegex::EndsWith(w.as_ref().as_bytes().into()));
            }
            StructuralTest::Matches(p) | StructuralTest::Capture(p) => {
                if shape.element != MatchElement::Token {
                    return Err(DirectCompileError::InvalidRegex);
                }
                let re = compile_pos_regex(p.as_ref(), &mut needles, ctx, pos, scr_re)?;
                if matches!(t, StructuralTest::Capture(_)) {
                    cap_p = compile_capture_pattern(p.as_ref(), re);
                } else {
                    matches.push(compile_compiled_regex(p.as_ref())?);
                }
            }
            StructuralTest::Excludes(p) => {
                if shape.element != MatchElement::Token {
                    return Err(DirectCompileError::InvalidRegex);
                }
                excludes.push(compile_compiled_regex(p.as_ref())?);
            }
            StructuralTest::LineHead => lh = Flag::Raised,
            StructuralTest::Line(n) => le = LineExact::Exact(*n),
            StructuralTest::Fact {
                property,
                comparison,
                value,
            } => {
                if super::is_flow(*property) {
                    ctx.needs_cfg = Flag::Raised;
                }
                let expected = match value {
                    StructuralFactValue::Number(n) => CompiledFactConst::Number(i64::from(*n)),
                    StructuralFactValue::Bytes(w) => {
                        CompiledFactConst::Bytes(w.as_ref().as_bytes().into())
                    }
                    StructuralFactValue::ByteSet(ws) => CompiledFactConst::ByteSet(
                        ws.iter().map(|w| w.as_ref().as_bytes().into()).collect(),
                    ),
                };
                fact_tests.push(CompiledFactTest {
                    property: *property,
                    operator: *comparison,
                    expected,
                });
            }
        }
    }
    let mut edges = Vec::with_capacity(shape.edges.len());
    for e in &shape.edges {
        if matches!(
            e.navigation,
            Navigation::Prev | Navigation::Prior | Navigation::Next | Navigation::Leading
        ) {
            ctx.needs_tokens = Flag::Raised;
        }
        let target = compile_shape(
            &e.target,
            ctx,
            flag(pos == Flag::Raised && pos_seal(e.seal)),
            Flag::Lowered,
        )?;
        let id = ctx.pack.next_edge;
        ctx.pack.next_edge = EdgeId(id.0.wrapping_add(1).max(1));
        edges.push(CompiledEdge {
            id,
            navigation: e.navigation,
            through: e.through.clone(),
            seal: e.seal,
            key: e.key,
            skip_descend_mask: KindMask::empty(),
            row_independent: Flag::Lowered,
            target,
        });
    }
    order_edges(&mut edges, ctx.has_window)?;
    let has_captures = flag(
        shape.capture != CaptureMode::Local
            || edges
                .iter()
                .any(|e| bind_seal(e.seal) && e.target.has_captures == Flag::Raised),
    );
    let mut km = KindMask::empty();
    let mut fits = !shape.kinds.is_empty();
    for &k in &shape.kinds {
        if usize::from(u16::from(k)) < 1024 {
            km.insert(k);
        } else {
            fits = false;
        }
    }
    let requires_after = flag(edges.iter().any(|e| {
        pos_seal(e.seal)
            && e.navigation == Navigation::After
            && e.target.element == MatchElement::Node
    }));
    let requires_before = flag(edges.iter().any(|e| {
        pos_seal(e.seal)
            && e.navigation == Navigation::Before
            && e.target.element == MatchElement::Node
    }));
    let needs_parent = flag(
        ctx.uses_index == Flag::Raised
            || shape.element != MatchElement::Node
            || edges.iter().any(|e| {
                matches!(
                    e.navigation,
                    Navigation::Parent
                        | Navigation::Nearest
                        | Navigation::Ancestor
                        | Navigation::After
                        | Navigation::Before
                        | Navigation::Prev
                        | Navigation::Prior
                        | Navigation::Next
                        | Navigation::Leading
                ) || e.target.needs_parent == Flag::Raised
            }),
    );
    Ok(CompiledShape {
        element: shape.element,
        kinds: shape.kinds.clone().into_boxed_slice(),
        kind_mask: if fits {
            TokenSelection::Only(km)
        } else {
            TokenSelection::All
        },
        tags: tags.into_boxed_slice(),
        op_spellings: op_s,
        exclude_op_spellings: ex_op.into_boxed_slice(),
        source_one_of: src_in.into_boxed_slice(),
        exclude_source_one_of: ex_src.into_boxed_slice(),
        field_index_tests: Box::new([]),
        fact_tests: fact_tests.into_boxed_slice(),
        fact_or_tests: Box::new([]),
        join_tests: Box::new([]),
        matches: matches.into_boxed_slice(),
        excludes: excludes.into_boxed_slice(),
        required_needles: needles.into_boxed_slice(),
        line_head: lh,
        line_exact: le,
        capture: shape.capture,
        capture_pattern: cap_p,
        edges: edges.into_boxed_slice(),
        has_captures,
        uses_index: ctx.uses_index,
        requires_after,
        requires_before,
        needs_parent,
    })
}

fn bound_slots(s: &CompiledShape, out: &mut BTreeSet<Count>) {
    match s.capture {
        CaptureMode::Project => drop(out.insert(Count(0))),
        CaptureMode::Operand(c) => drop(out.insert(c)),
        CaptureMode::Local => {}
    }
    for e in &s.edges {
        if bind_seal(e.seal) {
            bound_slots(&e.target, out);
        }
    }
}

pub(super) fn validate_shape(
    s: &CompiledShape,
    seen: &mut BTreeSet<Count>,
    outer: &BTreeSet<Count>,
) -> Result<(), DirectCompileError> {
    let mut avail = outer.clone();
    let slot = match s.capture {
        CaptureMode::Project => Some(Count(0)),
        CaptureMode::Operand(Count(0)) => return Err(DirectCompileError::InvalidCapture),
        CaptureMode::Operand(c) => Some(c),
        CaptureMode::Local => None,
    };
    if let Some(c) = slot {
        if !seen.insert(c) {
            return Err(DirectCompileError::InvalidCapture);
        }
        let _ = avail.insert(c);
    }
    for e in &s.edges {
        if let EdgeKey::Equal {
            sibling,
            owner,
            property,
        } = e.key
        {
            let ok_prop = matches!(
                property,
                MatchProperty::Text
                    | MatchProperty::Op
                    | MatchProperty::Start
                    | MatchProperty::End
                    | MatchProperty::FieldIndex
                    | MatchProperty::Fact(
                        SyntaxProperty::StaticName
                            | SyntaxProperty::QualifiedName
                            | SyntaxProperty::BindingId
                            | SyntaxProperty::ScopeId
                            | SyntaxProperty::StringDecoded
                            | SyntaxProperty::DecorationTarget
                            | SyntaxProperty::ExpressionKey
                    )
            );
            let mut ts = BTreeSet::new();
            bound_slots(&e.target, &mut ts);
            if !ok_prop || !avail.contains(&owner) || !ts.contains(&sibling) {
                return Err(DirectCompileError::CyclicEdgeKey);
            }
        }
        let mut branch = if bind_seal(e.seal) {
            std::mem::take(seen)
        } else {
            seen.clone()
        };
        validate_shape(&e.target, &mut branch, &avail)?;
        if bind_seal(e.seal) {
            *seen = branch;
            bound_slots(&e.target, &mut avail);
        }
    }
    Ok(())
}

fn order_edges(edges: &mut Vec<CompiledEdge>, has_w: Flag) -> Result<(), DirectCompileError> {
    let n = edges.len();
    for e in edges.iter() {
        if let EdgeKey::Equal { owner, .. } = e.key {
            let mut own = BTreeSet::new();
            bound_slots(&e.target, &mut own);
            if own.contains(&owner) {
                return Err(DirectCompileError::CyclicEdgeKey);
            }
        }
    }
    if n <= 1 {
        return Ok(());
    }
    let preserve = has_w == Flag::Raised
        && edges
            .iter()
            .filter(|e| bind_seal(e.seal) && e.target.has_captures == Flag::Raised)
            .count()
            > 1;
    let mut bound = vec![BTreeSet::new(); n];
    let mut owners = vec![BTreeSet::new(); n];
    fn collect_owners(e: &CompiledEdge, out: &mut BTreeSet<Count>) {
        if let EdgeKey::Equal { owner, .. } = e.key {
            let _ = out.insert(owner);
        }
        e.target.edges.iter().for_each(|s| collect_owners(s, out));
    }
    for (i, e) in edges.iter().enumerate() {
        if bind_seal(e.seal) {
            bound_slots(&e.target, &mut bound[i]);
        }
        collect_owners(e, &mut owners[i]);
        for s in &bound[i] {
            let _ = owners[i].remove(s);
        }
        if let EdgeKey::Equal { owner, .. } = e.key {
            let _ = owners[i].insert(owner);
        }
    }
    let (mut placed, mut order) = (vec![false; n], Vec::with_capacity(n));
    for _ in 0..n {
        let mut best: Option<(usize, (usize, usize, usize))> = None;
        for (i, e) in edges.iter().enumerate() {
            if placed[i]
                || !bound
                    .iter()
                    .enumerate()
                    .all(|(p, ps)| p == i || placed[p] || owners[i].is_disjoint(ps))
            {
                continue;
            }
            let cap = usize::from(bind_seal(e.seal) && e.target.has_captures == Flag::Raised);
            let axis = if preserve && cap == 1 {
                usize::MAX
            } else {
                match e.navigation {
                    Navigation::Parent => 0,
                    Navigation::Prev
                    | Navigation::Prior
                    | Navigation::Next
                    | Navigation::Leading => 1,
                    Navigation::Field(_) => 2,
                    Navigation::Child => 3,
                    Navigation::Nearest | Navigation::Ancestor => 4,
                    Navigation::After | Navigation::Before => 5,
                    Navigation::Descendant => 6,
                }
            };
            let k = (if preserve { cap } else { 0 }, axis, i);
            if best.is_none_or(|(_, bk)| k < bk) {
                best = Some((i, k));
            }
        }
        let (ch, _) = best.ok_or(DirectCompileError::CyclicEdgeKey)?;
        placed[ch] = true;
        order.push(ch);
    }
    let mut tmp: Vec<Option<CompiledEdge>> = edges.drain(..).map(Some).collect();
    for i in order {
        if let Some(e) = tmp[i].take() {
            edges.push(e);
        }
    }
    Ok(())
}
