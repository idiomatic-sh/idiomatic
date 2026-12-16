//! Compile a structural query over the captured edge tree, observing which stages succeed.
use super::{
    operator_catalog::PrefixInput,
    prefix,
    prefix_observed::{self, Counts},
};
use crate::builder::Inputs;
use crate::{
    builder,
    fixtures::{self, Oracle, Services},
    tables::{Store, TestTable},
};
use regex::bytes::Regex;
use ryo_operators::{
    compare::types::Comparator,
    kernel_prepare::interface::KernelPrepareServicePort,
    operands::types::ExistsMark,
    operator_catalog::errors::OperatorFault,
    prefix::interface::PrefixServicePort as _,
    prefix::types::{PrefixEpoch, SpanEpochs},
    prepare::concepts::{
        logical_program::interface::LogicalProgramServicePort,
        prefix::{
            constants::MAX_PATTERN_REGS,
            schema::{BuiltPattern, ChainState, PrefixCompiler},
            types::{
                AxisPatternDir, ChildCountIdx, ChildCountSpec, ExistentialCheck, NodeCheck,
                PatternChildOrdinal, PatternCountLit, PatternGuard, PrefixAtom, PrefixCondition,
                PrefixPredicateId, PrefixReg, TreePattern,
            },
        },
        prefix_anchors::{self, interface::PrefixAnchorsServicePort as _},
        prefix_fields,
        prefix_pattern_snapshot::{self, interface::PrefixPatternSnapshotServicePort},
        prefix_predicates::{self, interface::PrefixPredicatesServicePort as _},
    },
    run::{
        concepts::{
            prefix_match::{
                self,
                interface::PrefixMatchServicePort,
                types::{AnchorSource, EvalOutcome},
            },
            prefix_pattern_walk::{
                self,
                interface::PrefixPatternWalkServicePort,
                types::{PatternEvalCtx, WalkOutcome},
            },
        },
        interface::RunServicePort,
        types::{NodeTable, PrefixPassInput, TextCarriage},
    },
    snapshot::{
        schema::{PredicateIndex, PrefixAtomSnapshot, PrefixConditionSnapshot},
        types::PreparedRestoreFault,
    },
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::types::Position;
use ryo_tree::tree_read::{
    interface::TreeReadServicePort,
    types::{FileSummary, KindBits, Presence},
};
use std::ops::ControlFlow;

/// Observe one compilation without adding counters to the historical timings.
pub(crate) struct StagesReplay;
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for StagesReplay
{
    const OPERATION: OperationId = OperationId::new("prepare.structural-prefix");
    type Prepared = (
        PrefixInput,
        ComponentKit,
        Words,
        Option<(Tree, Services<K, D, G>)>,
    );
    type Expected = Oracle;
    type Output<'a> = (Result<NodeTable<TestTable>, OperatorFault>, Counts);
    fn prepare(
        capture: &Capture,
        (kit, words, (mut file, bind)): (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (input, expected) = prefix::prefix_fixture(
            capture,
            <Self as ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))>>::OPERATION,
        )?;
        input.populate(&mut file);
        let kit =
            kit.at_point("ryo_operators::prepare::concepts::prefix::service::compile_program");
        let services = bind(kit.clone(), &file, words.clone());
        Ok(Preparation {
            prepared: (input, kit, words, Some((file, services))),
            expected,
        })
    }
    fn run((input, kit, words, slot): &mut Self::Prepared) -> Self::Output<'_> {
        let counts = Counts::default();
        let result = (|| {
            let file = slot.take().ok_or(OperatorFault::NotRun)?;
            let compiler = prefix_observed::compiler(kit.clone(), words.clone(), &counts);
            let mut work =
                prefix::compile_with(file, words.clone(), input, kit.clone(), compiler, true)?;
            prefix::activate_prefix(&mut work);
            builder::execute(&mut work)
        })();
        (result, counts)
    }
    fn verify<'a>(expected: &Oracle, (actual, counts): Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        counts.verify(checks);
        fixtures::verify(expected, actual, checks);
    }
}

/// Isolate anchor selection from the later projection and table writer.
pub(crate) struct PrefixMatchReplay;
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for PrefixMatchReplay
{
    const OPERATION: OperationId = OperationId::new("run.walk-prefix");
    type Prepared = (Inputs<Tree>, Vec<u8>, ChainState, TreePattern, ComponentKit);
    type Expected = Vec<u64>;
    type Output<'a> = Result<Vec<u64>, ReplayError>;
    fn prepare(
        capture: &Capture,
        (kit, words, (mut file, bind)): (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (input, expected) = prefix::prefix_fixture(
            capture,
            <Self as ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))>>::OPERATION,
        )?;
        input.populate(&mut file);
        let kit = kit
            .at_point("ryo_operators::run::concepts::prefix_match::service::select_rarest_anchor");
        let services = bind(kit.clone(), &file, words.clone());
        let counts = Counts::default();
        let compiler = prefix_observed::compiler(kit.clone(), words.clone(), &counts);
        let mut work =
            prefix::compile_with((file, services), words, &input, kit.clone(), compiler, true)
                .map_err(fixtures::err)?;
        let chain = counts
            .edge
            .into_inner()
            .ok_or_else(|| fixtures::err("missing structural edge"))?;
        let anchors =
            prefix_anchors::factory::new(kit.clone(), prefix_fields::factory::new(kit.clone()));
        let built: BuiltPattern = Option::from(anchors.build_tree_pattern(&chain))
            .ok_or_else(|| fixtures::err("no identifier anchor"))?;
        let codec = prefix_pattern_snapshot::factory::new(kit.clone());
        let snapshot = codec.snap_tree_pattern(&built.pattern);
        let no_predicates = 0_usize.into();
        check_span_predicates(&codec, kit.clone())?;
        let pattern = codec
            .restore_tree_pattern(
                snapshot,
                no_predicates,
                work.worker.prefix().compiled_matcher_count(&work.plan),
            )
            .map_err(|fault| fixtures::err(format!("{fault:?}")))?;
        // Request identifier text so a truncated second token must force fallback.
        *work
            .input
            .text_policy
            .get_mut(3)
            .ok_or_else(|| fixtures::err("missing identifier policy"))? = TextCarriage::Carries;
        let ids = expected
            .columns
            .into_iter()
            .next()
            .ok_or_else(|| fixtures::err("missing identifier column"))?;
        Ok(Preparation {
            prepared: (work.input, work.context.bytes, chain, pattern, kit),
            expected: ids,
        })
    }
    fn run((input, bytes, chain, pattern, kit): &mut Self::Prepared) -> Self::Output<'_> {
        let pass = prefix_match::factory::new(kit.clone(), input.tree.lookup().clone());
        let walk = prefix_pattern_walk::factory::new(kit.clone(), pass.clone());
        let file = PrefixPassInput {
            tree: input.tree.as_ref(),
            source: bytes.as_slice().into(),
            kind_words: input.grammar_kinds.vocabulary_words(),
            field_words: input.grammar_fields.vocabulary_words(),
            text_kinds: &input.text_policy,
        };
        let frame = PatternEvalCtx {
            input: &file,
            predicates: &[],
            is_own: Presence::Present,
            limit: FileSummary::from(file.tree).own_end,
            has_embedded: Presence::Absent,
            file_epoch: PrefixEpoch(1),
        };
        identifiers(&pass, &walk, frame, pattern, chain.as_ref())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "ordered-identifiers",
            actual.and_then(|ids| {
                if ids == *expected {
                    Ok(())
                } else {
                    Err(fixtures::err(format!(
                        "unexpected identifier positions {ids:?}"
                    )))
                }
            }),
        );
    }
}

/// Both identifier spellings address the same dictionary word. Only code 3 occurs.
fn identifiers(
    pass: &impl PrefixMatchServicePort,
    walk: &impl PrefixPatternWalkServicePort,
    frame: PatternEvalCtx<'_>,
    pattern: &TreePattern,
    witnesses: &[ExistentialCheck],
) -> Result<Vec<u64>, ReplayError> {
    let codes = [KindBits::from(3), KindBits::from(6)];
    let count = walk.count_codes_postings(&frame, &codes);
    let anchor = pass
        .select_rarest_anchor(
            pattern,
            &[],
            frame.file_epoch,
            frame.is_own,
            &[count; MAX_PATTERN_REGS],
        )
        .map_err(fixtures::err)?;
    if usize::from(anchor.count) != 2
        || !matches!(anchor.source, AnchorSource::KindCodes)
        || walk.presence(&frame, codes[0]) != Presence::Present
        || walk.presence(&frame, codes[1]) != Presence::Absent
    {
        return Err(fixtures::err("identifier postings differ"));
    }
    check_spans(pass, walk, frame, &codes)?;
    let root = Position::from(0);
    let children: Vec<_> = walk.children(&frame, root).collect();
    if children != [Position::from(1), Position::from(2)] {
        return Err(fixtures::err("block children differ"));
    }
    let counts = [ChildCountSpec::default()];
    let leaf = PatternGuard::ChildCountLit(
        PrefixReg::default(),
        ChildCountIdx::default(),
        Comparator::Equal,
        PatternCountLit::default(),
    );
    if walk.eval_guards(&frame, &[leaf], &counts, &[root; MAX_PATTERN_REGS]) != EvalOutcome::NoMatch
    {
        return Err(fixtures::err(
            "block with identifiers passed the leaf guard",
        ));
    }
    let first = PatternGuard::OrdinalLit(
        PrefixReg::default(),
        Comparator::Equal,
        PatternChildOrdinal::default(),
    );
    let mut ids = Vec::new();
    for child in children {
        let parents: Vec<_> = walk
            .axis(
                &frame,
                child,
                AxisPatternDir::Parent,
                &NodeCheck::default(),
                ExistsMark::Unmarked,
                &mut Vec::new(),
            )
            .collect();
        if parents != [ControlFlow::Continue(root)]
            || witnesses.len() != 4
            || witnesses.iter().any(|check| {
                walk.eval_existential_check(&frame, check, child, &mut Vec::new())
                    != EvalOutcome::Match
            })
        {
            return Err(fixtures::err(
                "identifier failed block parent or exclusion check",
            ));
        }
        match walk.eval_guards(&frame, &[leaf, first], &counts, &[child; MAX_PATTERN_REGS]) {
            EvalOutcome::Match => ids.push(u64::from(u32::from(child))),
            EvalOutcome::NoMatch => {}
            EvalOutcome::Fallback => return Err(fixtures::err("ordinal guard declined")),
        }
    }
    Ok(ids)
}

/// A new file epoch invalidates the successful validation of the complete source.
fn check_spans(
    pass: &impl PrefixMatchServicePort,
    walk: &impl PrefixPatternWalkServicePort,
    frame: PatternEvalCtx<'_>,
    codes: &[KindBits],
) -> Result<(), ReplayError> {
    let mut epochs = SpanEpochs::default();
    let short = PrefixPassInput {
        source: b"a".as_slice().into(),
        ..*frame.input
    };
    let truncated = PatternEvalCtx {
        input: &short,
        file_epoch: PrefixEpoch(2),
        ..frame
    };
    if walk.validate_text_buckets(&frame, codes, &[], Presence::Absent, &mut epochs)
        != WalkOutcome::Done
        || walk.validate_text_buckets(&truncated, codes, &[], Presence::Absent, &mut epochs)
            != WalkOutcome::Fallback
        || !matches!(
            pass.validate_text_span(short.tree, short.source, short.text_kinds, 2.into()),
            Err(OperatorFault::InvalidSpan)
        )
    {
        return Err(fixtures::err("truncated identifier validation differs"));
    }
    Ok(())
}

/// The two source bytes occupy separate regex slots, even across a repeated request.
fn check_span_predicates(
    codec: &impl PrefixPatternSnapshotServicePort,
    kit: ComponentKit,
) -> Result<(), ReplayError> {
    let predicates = prefix_predicates::factory::new(kit);
    let mut compiler = PrefixCompiler::default();
    for (source, index) in [("^a$", 0), ("^b$", 1), ("^a$", 0)] {
        let regex = Regex::new(source).map_err(fixtures::err)?;
        let id: PrefixPredicateId =
            Option::from(predicates.intern_span_regex(&mut compiler, &regex))
                .ok_or_else(|| fixtures::err("span predicate declined"))?;
        let actual = PrefixCondition::All(Box::new([PrefixAtom::SpanRegex(id)]));
        let expected = PrefixConditionSnapshot::All(vec![PrefixAtomSnapshot::SpanRegex(
            PredicateIndex(index),
        )]);
        let restored = codec.restore_condition(expected.clone(), 2_usize.into());
        if codec.snap_condition(&actual) != expected
            || !matches!(&restored, Ok(value) if value == &actual)
        {
            return Err(fixtures::err("span predicate index differs"));
        }
        let invalid = codec.restore_condition(expected, 0_usize.into());
        if !matches!(invalid, Err(PreparedRestoreFault::InvalidPrefixIndex)) {
            return Err(fixtures::err("accepted missing span predicate"));
        }
    }
    Ok(())
}
