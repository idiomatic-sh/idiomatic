//! Compile eligible single-node syntax prefix chains from `BoundGraph` into a flat CSR program.

use super::schema::{
    ChainState, CompiledExpr, KindConstraint, MatcherKey, PredKey, PrefixCompiler,
};
use super::types::{
    BytePredicate, PrefixAtom, PrefixDedup, PrefixDispatchOffset, PrefixFingerprint, PrefixMatcher,
    PrefixMatcherId, PrefixMaterializeMode, PrefixNodeBinding, PrefixOutCol, PrefixPhysicalCol,
    SyntaxPrefixProgram,
};
use crate::compare::types::LiteralWord;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operator_catalog::collections::operators::select::types::{Multiplicity, Selection};
use crate::operator_catalog::collections::operators::source_matches::item::SourceMatchesArguments;
use crate::operator_catalog::concepts::arguments::types::{CountMark, OptionalColumn, ProbeMark};
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::demands::service::plan_index;
use crate::prepare::concepts::prefix_predicates::service::{
    and_expr, compile_scalar, condition_needs, extract_kinds, intern_predicate, simplify_for_kinds,
};
use crate::prepare::types::{
    BoundGraph, BoundNode, BoundSource, FaultRisk, Producer, RelationInput, StepScope, TreeForm,
};
use ryo_symbols::Lookup;
use ryo_table::{CellWord, ColumnNumber, Shape};
use ryo_tree::Presence;

/// Map a physical column ordinal (`0..=4`) of `TreeForm::Elements` to [`PrefixPhysicalCol`].
fn physical_col(ordinal: ColumnNumber) -> Option<PrefixPhysicalCol> {
    match u32::from(ordinal) {
        0 => Some(PrefixPhysicalCol::Id),
        1 => Some(PrefixPhysicalCol::Kind),
        2 => Some(PrefixPhysicalCol::Text),
        3 => Some(PrefixPhysicalCol::File),
        4 => Some(PrefixPhysicalCol::Span),
        _ => None,
    }
}

/// Build the initial [`ChainState`] for a direct `BoundSource::Tree { form: Elements, .. }`.
fn tree_source_chain(
    relation: RelationInput,
    columns: &[ColumnNumber],
    shape: &Shape,
) -> Option<ChainState> {
    let width = ryo_table::table::service::columns(shape).len();
    let mut output_cols = Vec::with_capacity(width);
    let mut reads_base_text = Presence::Absent;
    if columns.is_empty() {
        for idx in 0..width {
            let Ok(raw_idx) = u32::try_from(idx) else {
                return None;
            };
            let col = physical_col(ColumnNumber::from(raw_idx))?;
            if col == PrefixPhysicalCol::Text {
                reads_base_text = Presence::Present;
            }
            output_cols.push(PrefixOutCol::Tree(col));
        }
    } else {
        if columns.len() != width {
            return None;
        }
        for &ord in columns {
            let col = physical_col(ord)?;
            if col == PrefixPhysicalCol::Text {
                reads_base_text = Presence::Present;
            }
            output_cols.push(PrefixOutCol::Tree(col));
        }
    }
    Some(ChainState {
        relation,
        reads_base_text,
        output_cols: output_cols.into_boxed_slice(),
        expr: CompiledExpr::True,
        dedup: PrefixDedup::None,
        mode: PrefixMaterializeMode::Direct,
    })
}

/// Compile one single-source `Select` step on top of `prev`.
fn compile_select(
    prev: &ChainState,
    selection: &Selection,
    symbols: &impl Lookup,
    compiler: &mut PrefixCompiler,
) -> Option<ChainState> {
    use crate::compare::types::Scalar;
    if selection.admission.is_some() || prev.mode != PrefixMaterializeMode::Direct {
        return None;
    }
    if prev.dedup == PrefixDedup::Distinct && selection.multiplicity == Multiplicity::All {
        return None;
    }
    let mut output_cols = Vec::with_capacity(selection.values.len());
    for value in &selection.values {
        match value {
            Scalar::Column(source, col, _) if usize::from(*source) == 0 => {
                let Ok(idx) = usize::try_from(u32::from(*col)) else {
                    return None;
                };
                output_cols.push(*prev.output_cols.get(idx)?);
            }
            Scalar::Value(kind, word) => output_cols.push(PrefixOutCol::Const(*kind, *word)),
            Scalar::Column(..)
            | Scalar::Compare(..)
            | Scalar::And(..)
            | Scalar::Or(..)
            | Scalar::Not(_)
            | Scalar::Member(..)
            | Scalar::MemberSet(..)
            | Scalar::Test(..)
            | Scalar::RejectedPattern(..)
            | Scalar::Call(..) => return None,
        }
    }
    let step_expr = compile_scalar(
        &selection.condition,
        &prev.output_cols,
        symbols,
        compiler,
        prev.reads_base_text,
    )?;
    let expr = and_expr(prev.expr.clone(), step_expr, Presence::Absent);
    if prev.reads_base_text == Presence::Present {
        let prev_kinds = extract_kinds(&prev.expr, Presence::Present);
        if matches!(prev_kinds, KindConstraint::Only(_))
            && extract_kinds(&expr, Presence::Present) != prev_kinds
        {
            return None;
        }
    }
    let has_id = output_cols
        .iter()
        .any(|col| matches!(col, PrefixOutCol::Tree(PrefixPhysicalCol::Id)));
    let dedup = if selection.multiplicity == Multiplicity::Distinct && !has_id {
        PrefixDedup::Distinct
    } else {
        PrefixDedup::None
    };
    Some(ChainState {
        relation: prev.relation,
        reads_base_text: prev.reads_base_text,
        output_cols: output_cols.into_boxed_slice(),
        expr,
        dedup,
        mode: PrefixMaterializeMode::Direct,
    })
}

/// Compile one span-safe `SourceMatches` step on top of `prev`.
fn compile_source_matches(
    prev: &ChainState,
    bound: &BoundNode,
    args: &SourceMatchesArguments,
    compiler: &mut PrefixCompiler,
) -> Option<ChainState> {
    if prev.mode != PrefixMaterializeMode::Direct {
        return None;
    }
    if !matches!(args.capture, OptionalColumn::Unwritten)
        || !matches!(args.capture_output, OptionalColumn::Unwritten)
        || !matches!(args.capture_text_output, OptionalColumn::Unwritten)
        || !matches!(args.capture_line_output, OptionalColumn::Unwritten)
        || !args.capture_texts.is_empty()
    {
        return None;
    }
    let step = bound.binding.as_ref()?;
    let BoundOperation::Pattern(Ok(regex)) = &step.as_ref().as_ref().data else {
        return None;
    };
    let source_shape = bound.source_shapes.first()?;
    let Ok(span_ord) =
        crate::operator_catalog::concepts::columns::service::ordinal(source_shape, &args.span)
    else {
        return None;
    };
    let Ok(span_idx) = usize::try_from(u32::from(span_ord)) else {
        return None;
    };
    if prev.output_cols.get(span_idx) != Some(&PrefixOutCol::Tree(PrefixPhysicalCol::Span)) {
        return None;
    }
    if let OptionalColumn::Written(base_line) = &args.base_line {
        let Ok(_ord) =
            crate::operator_catalog::concepts::columns::service::ordinal(source_shape, base_line)
        else {
            return None;
        };
    }
    let pred_id = intern_predicate(
        compiler,
        PredKey::Regex(regex.as_str().into()),
        BytePredicate::Regex(regex.clone()),
    )?;
    let expr = and_expr(
        prev.expr.clone(),
        CompiledExpr::Atom(PrefixAtom::SpanRegex(pred_id)),
        Presence::Absent,
    );
    Some(ChainState {
        relation: prev.relation,
        reads_base_text: prev.reads_base_text,
        output_cols: prev.output_cols.clone(),
        expr,
        dedup: prev.dedup,
        mode: PrefixMaterializeMode::Fallback,
    })
}

/// Compile one `Project` step on top of `prev` (including existential `SourceMatches`).
fn compile_project(prev: &ChainState, col_ordinals: &[ColumnNumber]) -> Option<ChainState> {
    let mut output_cols = Vec::with_capacity(col_ordinals.len());
    for &ord in col_ordinals {
        let Ok(idx) = usize::try_from(u32::from(ord)) else {
            return None;
        };
        output_cols.push(*prev.output_cols.get(idx)?);
    }
    let has_id = output_cols
        .iter()
        .any(|col| matches!(col, PrefixOutCol::Tree(PrefixPhysicalCol::Id)));
    Some(ChainState {
        relation: prev.relation,
        reads_base_text: prev.reads_base_text,
        output_cols: output_cols.into_boxed_slice(),
        expr: prev.expr.clone(),
        dedup: if has_id {
            PrefixDedup::None
        } else {
            PrefixDedup::Distinct
        },
        mode: PrefixMaterializeMode::Direct,
    })
}

/// Map each dictionary kind word in `kind_words` to the grammar codes that carry it.
fn map_kind_word_codes(
    kind_words: &[CellWord],
) -> rustc_hash::FxHashMap<LiteralWord, Vec<ryo_tree::KindBits>> {
    let mut word_to_codes: rustc_hash::FxHashMap<LiteralWord, Vec<ryo_tree::KindBits>> =
        rustc_hash::FxHashMap::default();
    for (code_idx, &word) in kind_words.iter().enumerate() {
        if let Ok(code) = u16::try_from(code_idx) {
            word_to_codes
                .entry(LiteralWord(u64::from(word)))
                .or_default()
                .push(ryo_tree::KindBits::from(code));
        }
    }
    word_to_codes
}

/// Scatter one matcher into CSR `entries` across all grammar codes for its required kinds.
fn scatter_matcher(
    id: PrefixMatcherId,
    matcher: &PrefixMatcher,
    word_to_codes: &rustc_hash::FxHashMap<LiteralWord, Vec<ryo_tree::KindBits>>,
    cursor: &mut [PrefixDispatchOffset],
    entries: &mut [PrefixMatcherId],
) {
    for &word in &matcher.required_kinds {
        let Some(codes) = word_to_codes.get(&word) else {
            continue;
        };
        for &code in codes {
            let Some(pos) = cursor.get_mut(usize::from(u16::from(code))) else {
                continue;
            };
            let dst = usize::try_from(pos.0).unwrap_or(usize::MAX);
            if let Some(entry) = entries.get_mut(dst) {
                *entry = id;
            }
            pos.0 = pos.0.saturating_add(1);
        }
    }
}

/// Build the flat CSR `(kind_offsets, kind_entries)` indexed by `u16 KindBits`.
pub(crate) fn build_kind_dispatch(
    matchers: &[PrefixMatcher],
    kind_words: &[CellWord],
    offsets: &mut Vec<PrefixDispatchOffset>,
    entries: &mut Vec<PrefixMatcherId>,
) {
    offsets.clear();
    entries.clear();
    if kind_words.is_empty() || matchers.is_empty() {
        return;
    }
    let word_to_codes = map_kind_word_codes(kind_words);
    let kind_count = kind_words.len();
    let mut counts = vec![0_u32; kind_count];
    for matcher in matchers {
        for &word in &matcher.required_kinds {
            if let Some(codes) = word_to_codes.get(&word) {
                for &code in codes {
                    if let Some(slot) = counts.get_mut(usize::from(u16::from(code))) {
                        *slot = slot.saturating_add(1);
                    }
                }
            }
        }
    }
    offsets.resize(kind_count + 1, PrefixDispatchOffset(0));
    let mut total = 0_u32;
    for (idx, count) in counts.iter().enumerate() {
        if let Some(slot) = offsets.get_mut(idx) {
            *slot = PrefixDispatchOffset(total);
        }
        total = total.saturating_add(*count);
    }
    if let Some(last) = offsets.last_mut() {
        *last = PrefixDispatchOffset(total);
    }
    let Ok(total_usize) = usize::try_from(total) else {
        offsets.clear();
        return;
    };
    entries.resize(total_usize, PrefixMatcherId(0));
    let mut cursor = offsets.clone();
    for (matcher_idx, matcher) in matchers.iter().enumerate() {
        let Ok(mid) = u32::try_from(matcher_idx) else {
            break;
        };
        scatter_matcher(
            PrefixMatcherId(mid),
            matcher,
            &word_to_codes,
            &mut cursor,
            entries,
        );
    }
}

/// Mix one word into an FNV-1a [`PrefixFingerprint`].
fn mix_fingerprint(hash: &mut PrefixFingerprint, value: PrefixFingerprint) {
    hash.0 ^= value.0;
    hash.0 = hash.0.wrapping_mul(0x0100_0000_01b3);
}

/// Compute a deterministic 64-bit FNV-1a fingerprint over graph topology, matchers, and bindings.
fn compute_fingerprint(
    graph: &BoundGraph,
    matchers: &[PrefixMatcher],
    node_to_matcher: &[Option<PrefixMatcherId>],
) -> PrefixFingerprint {
    let mut hash = PrefixFingerprint(0xcbf2_9ce4_8422_2325);
    mix_fingerprint(
        &mut hash,
        PrefixFingerprint(u64::try_from(matchers.len()).unwrap_or(u64::MAX)),
    );
    mix_fingerprint(
        &mut hash,
        PrefixFingerprint(u64::try_from(graph.nodes.len()).unwrap_or(u64::MAX)),
    );
    for matcher in matchers {
        mix_fingerprint(
            &mut hash,
            PrefixFingerprint(u64::from(u32::from(matcher.relation))),
        );
        mix_fingerprint(
            &mut hash,
            PrefixFingerprint(u64::try_from(matcher.required_kinds.len()).unwrap_or(u64::MAX)),
        );
        for &word in &matcher.required_kinds {
            mix_fingerprint(&mut hash, PrefixFingerprint(word.0));
        }
    }
    for (node, entry) in graph.nodes.iter().zip(node_to_matcher) {
        mix_fingerprint(
            &mut hash,
            PrefixFingerprint(entry.map_or(u64::MAX, |id| u64::from(id.0))),
        );
        mix_fingerprint(
            &mut hash,
            PrefixFingerprint(u64::try_from(node.inputs.len()).unwrap_or(u64::MAX)),
        );
        for &input in &node.inputs {
            mix_fingerprint(&mut hash, PrefixFingerprint(u64::from(u32::from(input))));
        }
    }
    if hash.0 == 0 {
        hash.0 = 1;
    }
    hash
}

/// Resolve the input chain for a single-source `Select` step and compile it.
fn compile_select_bound(
    bound: &BoundNode,
    selection: &Selection,
    chains: &[Option<ChainState>],
    symbols: &impl Lookup,
    compiler: &mut PrefixCompiler,
) -> Option<ChainState> {
    match (bound.producers.first(), bound.sources.first()) {
        (
            Some(Producer::Relation(rel)),
            Some(BoundSource::Tree {
                form: TreeForm::Elements,
                columns,
                ..
            }),
        ) => {
            let base = bound
                .source_shapes
                .first()
                .and_then(|shape| tree_source_chain(*rel, columns, shape))?;
            compile_select(&base, selection, symbols, compiler)
        }
        (Some(Producer::Node(src_id)), _) => {
            let prev = chains.get(plan_index(*src_id).0).and_then(Option::as_ref)?;
            compile_select(prev, selection, symbols, compiler)
        }
        _ => None,
    }
}

/// Attempt to advance a prefix [`ChainState`] across `bound`.
fn compile_bound_step(
    bound: &BoundNode,
    chains: &[Option<ChainState>],
    symbols: &impl Lookup,
    compiler: &mut PrefixCompiler,
) -> Option<ChainState> {
    if bound.lifetime != StepScope::PerFile || bound.fault.is_some() {
        return None;
    }
    match &bound.call {
        OperatorCall::Base(_)
            if bound.profile.subgraph_may_fault == FaultRisk::Clean
                && let [Producer::Relation(rel)] = bound.producers.as_slice()
                && let [
                    BoundSource::Tree {
                        form: TreeForm::Elements,
                        columns,
                        ..
                    },
                ] = bound.sources.as_slice() =>
        {
            tree_source_chain(*rel, columns, &bound.shape)
        }
        OperatorCall::Select(args)
            if bound.profile.subgraph_may_fault == FaultRisk::Clean
                && args.sources.len() == 1
                && args.probe == ProbeMark::Unmarked
                && args.count == CountMark::Unmarked
                && bound.producers.len() == 1
                && let Some(step) = &bound.binding
                && let BoundOperation::Select(selection) = &step.as_ref().as_ref().data =>
        {
            compile_select_bound(bound, selection, chains, symbols, compiler)
        }
        OperatorCall::SourceMatches(args)
            if let [Producer::Node(src_id)] = bound.producers.as_slice() =>
        {
            chains
                .get(plan_index(*src_id).0)
                .and_then(Option::as_ref)
                .and_then(|prev| compile_source_matches(prev, bound, args, compiler))
        }
        OperatorCall::Project(_)
            if let [Producer::Node(src_id)] = bound.producers.as_slice()
                && let Some(step) = &bound.binding
                && let BoundOperation::Columns(col_ordinals) = &step.as_ref().as_ref().data =>
        {
            chains
                .get(plan_index(*src_id).0)
                .and_then(Option::as_ref)
                .and_then(|prev| compile_project(prev, col_ordinals))
        }
        OperatorCall::Base(_)
        | OperatorCall::Select(_)
        | OperatorCall::SourceMatches(_)
        | OperatorCall::Project(_)
        | OperatorCall::Antijoin(_)
        | OperatorCall::AsOf(_)
        | OperatorCall::Axis(_)
        | OperatorCall::Capture(_)
        | OperatorCall::Closure(_)
        | OperatorCall::Cycles(_)
        | OperatorCall::Difference(_)
        | OperatorCall::Extend(_)
        | OperatorCall::FitsRendered(_)
        | OperatorCall::Follow(_)
        | OperatorCall::GroupCount(_)
        | OperatorCall::GroupDigest(_)
        | OperatorCall::GroupMax(_)
        | OperatorCall::GroupMin(_)
        | OperatorCall::GroupOrdinal(_)
        | OperatorCall::Intersection(_)
        | OperatorCall::Order(_)
        | OperatorCall::OrderedDfs(_)
        | OperatorCall::OrderedMatch(_)
        | OperatorCall::Prefixes(_)
        | OperatorCall::Rank(_)
        | OperatorCall::RenderSyntax(_)
        | OperatorCall::Replace(_)
        | OperatorCall::Rows(_)
        | OperatorCall::SpanBetween(_)
        | OperatorCall::SpanBounds(_)
        | OperatorCall::SubtreeClass(_)
        | OperatorCall::Union(_)
        | OperatorCall::Words(_)
        | OperatorCall::Worklist(_) => None,
    }
}

/// Intern a deduplicated [`PrefixMatcher`] for `chain` when it carries a finite kind constraint.
fn register_chain_matcher(
    chain: &ChainState,
    compiler: &mut PrefixCompiler,
) -> Option<PrefixNodeBinding> {
    let KindConstraint::Only(required) = extract_kinds(&chain.expr, chain.reads_base_text) else {
        return None;
    };
    if required.is_empty() {
        return None;
    }
    let condition = simplify_for_kinds(chain.expr.clone(), &required)?;
    let required_kinds = required.into_boxed_slice();
    let key = MatcherKey {
        relation: chain.relation,
        required_kinds: required_kinds.clone(),
        condition: condition.clone(),
        reads_base_text: chain.reads_base_text,
    };
    let matcher = if let Some(&existing) = compiler.matcher_index.get(&key) {
        existing
    } else {
        let Ok(raw_id) = u32::try_from(compiler.matchers.len()) else {
            return None;
        };
        let id = PrefixMatcherId(raw_id);
        let needs = condition_needs(&condition);
        compiler.matchers.push(PrefixMatcher {
            relation: chain.relation,
            required_kinds,
            condition,
            reads_base_text: chain.reads_base_text,
            needs_text: needs.text,
            needs_span: needs.span,
        });
        let _old = compiler.matcher_index.insert(key, id);
        id
    };
    Some(PrefixNodeBinding {
        matcher,
        output: chain.output_cols.clone(),
        dedup: chain.dedup,
        mode: chain.mode,
    })
}

/// Compile all eligible per-file single-node syntax prefix chains in `graph`.
pub(crate) fn compile_program(
    graph: &BoundGraph,
    kind_words: &[CellWord],
    symbols: &impl Lookup,
) -> SyntaxPrefixProgram {
    let has_tree_elements = graph.nodes.iter().any(|bound| {
        bound.sources.iter().any(|src| {
            matches!(
                src,
                BoundSource::Tree {
                    form: TreeForm::Elements,
                    ..
                }
            )
        })
    });
    if !has_tree_elements {
        return SyntaxPrefixProgram::default();
    }
    let count = graph.nodes.len();
    let mut chains: Vec<Option<ChainState>> = vec![None; count];
    let mut node_to_binding: Vec<Option<PrefixNodeBinding>> = vec![None; count];
    let mut node_to_matcher: Vec<Option<PrefixMatcherId>> = vec![None; count];
    let mut compiler = PrefixCompiler::default();

    for (idx, bound) in graph.nodes.iter().enumerate() {
        let Some(chain) = compile_bound_step(bound, &chains, symbols, &mut compiler) else {
            continue;
        };
        let is_base = matches!(bound.call, OperatorCall::Base(_));
        if let Some(binding) = register_chain_matcher(&chain, &mut compiler) {
            if let Some(slot) = node_to_matcher.get_mut(idx) {
                *slot = Some(binding.matcher);
            }
            if let Some(slot) = node_to_binding.get_mut(idx) {
                *slot = Some(binding);
            }
            if let Some(slot) = chains.get_mut(idx) {
                *slot = Some(chain);
            }
        } else if is_base || chain.reads_base_text == Presence::Absent {
            if let Some(slot) = chains.get_mut(idx) {
                *slot = Some(chain);
            }
        } else {
            // Unfiltered select reading base text cannot fuse downstream without altering span faults.
        }
    }

    if compiler.matchers.is_empty() {
        return SyntaxPrefixProgram::default();
    }

    let mut kind_offsets = Vec::new();
    let mut kind_entries = Vec::new();
    let kind_words_snapshot: Box<[LiteralWord]> =
        if !kind_words.is_empty() && !compiler.matchers.is_empty() {
            build_kind_dispatch(
                &compiler.matchers,
                kind_words,
                &mut kind_offsets,
                &mut kind_entries,
            );
            kind_words
                .iter()
                .map(|word| LiteralWord(u64::from(*word)))
                .collect()
        } else {
            Box::new([])
        };
    let fingerprint = compute_fingerprint(graph, &compiler.matchers, &node_to_matcher);
    SyntaxPrefixProgram {
        fingerprint,
        kind_words_snapshot,
        kind_offsets: kind_offsets.into_boxed_slice(),
        kind_entries: kind_entries.into_boxed_slice(),
        predicates: compiler.predicates.into_boxed_slice(),
        matchers: compiler.matchers.into_boxed_slice(),
        node_to_binding: node_to_binding.into_boxed_slice(),
        node_to_matcher: node_to_matcher.into_boxed_slice(),
    }
}
