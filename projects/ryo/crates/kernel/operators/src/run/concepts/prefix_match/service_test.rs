//! Unit proofs for `run::concepts::prefix_match::service` span/text resolution and condition eval.
#![cfg(test)]
use super::interface::PrefixMatchServicePort;
use super::types::{AnchorChoice, AnchorSource, ChildCountOutcome, GuardEvalCtx};
use super::types::{ConditionInput, SpanBytes};
use crate::compare::types::LiteralWord;
use crate::file_resources::types::OpenFileBytes;
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::types::PrefixEpoch;
use crate::prepare::concepts::prefix::constants::MAX_PATTERN_REGS;
use crate::prepare::concepts::prefix::types::FieldCondition;
use crate::prepare::concepts::prefix::types::{
    AnchorPlan, AnchorWeight, ChildCountSpec, NodeCheck, PatternGuard, PrefixReg, TreePattern,
};
use crate::prepare::concepts::prefix::types::{
    BytePredicate, PrefixAtom, PrefixCondition, PrefixPatternBytes, PrefixPredicateId,
};
use crate::run::concepts::prefix_match::types::ConditionOutcome;
use crate::run::concepts::prefix_match::types::EvalOutcome;
use crate::run::service_test::Recording;
use crate::run::types::PrefixPassInput;
use crate::run::types::TextCarriage;
use instrumentation::Off;
use instrumentation::recording::{Recorder, Snapshot};
use ryo_table::table::types::{ByteSpan, Count, Position};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::Element;
use ryo_tree::tree_read::types::{FileColumns, Presence, TokenDemand, TokenProjection, TokenText};

#[test]
fn resolve_text_respects_carriage_and_decoded_override() {
    let mut tree = crate::run_factory::empty_tree();
    let sink = tree.writer(4.into());
    sink.enter_node(1.into(), 0.into(), 0.into());
    sink.decoded_token(2.into(), 0.into(), 0.into(), 3.into(), "dec".into());
    sink.leave_node(3.into());
    let read = sink.finished();

    let omitted = super::factory::new(Off, read.lookup().clone())
        .resolve_text(
            read.as_ref(),
            OpenFileBytes::from(b"raw".as_slice()),
            1.into(),
            TextCarriage::Omitted,
        )
        .expect("omitted");
    assert_eq!(<&[u8]>::from(omitted), b"");
    let decoded = super::factory::new(Off, read.lookup().clone())
        .resolve_text(
            read.as_ref(),
            OpenFileBytes::from(b"raw".as_slice()),
            1.into(),
            TextCarriage::Carries,
        )
        .expect("decoded");
    assert_eq!(<&[u8]>::from(decoded), b"dec");
}

#[test]
fn only_invalid_spans_can_be_ignored_by_a_text_independent_condition() {
    for (fault, expected) in [
        (OperatorFault::InvalidSpan, EvalOutcome::Match),
        (OperatorFault::WrongBinding, EvalOutcome::Fallback),
    ] {
        assert_eq!(
            ConditionOutcome::from(ConditionInput {
                cond: &PrefixCondition::Always,
                predicates: &[],
                kind_word: LiteralWord(1),
                text: &Err(fault),
                span: SpanBytes::NoSpan,
            })
            .0,
            expected
        );
    }
}

#[test]
fn eval_condition_signals_fallback_on_missing_text_or_invalid_span() {
    let preds = [BytePredicate::Eq(PrefixPatternBytes(Box::from(*b"abc")))];
    let text_cond = PrefixCondition::All(Box::from([PrefixAtom::Text(PrefixPredicateId(0))]));
    assert_eq!(
        ConditionOutcome::from(ConditionInput {
            cond: &text_cond,
            predicates: &preds,
            kind_word: LiteralWord(1),
            text: &Err(OperatorFault::InvalidSpan),
            span: SpanBytes::NoSpan
        })
        .0,
        EvalOutcome::Fallback
    );
    let span_cond = PrefixCondition::All(Box::from([PrefixAtom::SpanRegex(PrefixPredicateId(0))]));
    assert_eq!(
        ConditionOutcome::from(ConditionInput {
            cond: &span_cond,
            predicates: &preds,
            kind_word: LiteralWord(1),
            text: &Ok(b"abc".as_slice().into()),
            span: SpanBytes::Invalid
        })
        .0,
        EvalOutcome::Fallback
    );
    let mut tree = crate::run_factory::empty_tree();
    let sink = tree.writer(4.into());
    sink.enter_node(1.into(), 0.into(), 0.into());
    sink.leave_node(99.into());
    let read = sink.finished();
    assert!(matches!(
        SpanBytes::from((
            Element::from((read.as_ref(), 0.into())).span,
            OpenFileBytes::from(b"hi".as_slice())
        )),
        SpanBytes::Invalid
    ));
}

#[test]
fn checks_the_same_token_through_the_worker_lookup_and_pattern_guards() {
    let mut tree = crate::run_factory::empty_tree();
    let sink = tree.writer(2.into());
    sink.enter_node(0.into(), 0.into(), 0.into());
    sink.token(1.into(), 0.into(), 0.into(), 3.into());
    sink.leave_node(3.into());
    let read = sink.finished();
    let kit = Recorder::default();
    check(
        &super::factory::new(kit.clone(), read.lookup().clone()),
        read.as_ref(),
    );
    let recorded = kit.snapshot().unwrap();
    let point = &recorded.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::prefix_match::service::select_rarest_anchor"];
    assert_eq!(point.calls, 5);
}

/// Register, posting count and whether candidates come from the kind index.
#[derive(Debug, PartialEq, Eq)]
struct AnchorSummary(PrefixReg, Count, bool);
impl From<&AnchorChoice<'_>> for AnchorSummary {
    fn from(choice: &AnchorChoice<'_>) -> Self {
        Self(
            choice.plan.anchor,
            choice.count,
            matches!(choice.source, AnchorSource::KindCodes),
        )
    }
}

fn check(service: &impl PrefixMatchServicePort<Kit = Recorder>, tree: &FileColumns) {
    let empty = Recording(Snapshot::default());
    assert_eq!(service.operation_observer(), &empty);
    assert_eq!(
        service.reader().presence_of(tree, 7.into()),
        Presence::Absent
    );
    let source = OpenFileBytes::from(b"abc".as_slice());
    let short = OpenFileBytes::from(b"ab".as_slice());
    let carriage = [TextCarriage::Omitted, TextCarriage::Carries];
    let token = Position::from(1);
    assert_eq!(
        service.reader().presence_of(tree, 1.into()),
        Presence::Present
    );
    assert_eq!(
        service.resolve_text(tree, source, token, TextCarriage::Carries),
        Ok(b"abc".as_slice().into())
    );
    assert_eq!(
        service.resolve_text(tree, short, token, TextCarriage::Carries),
        Err(OperatorFault::InvalidSpan)
    );
    assert_eq!(
        service.validate_text_span(tree, source, &carriage, token),
        Ok(())
    );
    assert_eq!(
        service.validate_text_span(tree, short, &carriage, token),
        Err(OperatorFault::InvalidSpan)
    );

    let file = PrefixPassInput {
        tree,
        source,
        kind_words: &[101.into(), 102.into()],
        field_words: &[],
        text_kinds: &carriage,
    };
    let child = token_check();
    let root = Position::from(0);
    assert_eq!(
        service.eval_node_check(&file, &child, &[], root),
        EvalOutcome::NoMatch
    );
    assert_eq!(
        service.eval_node_check(&file, &child, &[], token),
        EvalOutcome::Match
    );
    let ctx = GuardEvalCtx {
        predicates: &[],
        input: &file,
        is_own: Presence::Present,
        limit: 2.into(),
        has_embedded: Presence::Absent,
    };
    let spec = ChildCountSpec {
        child_check: child.clone(),
        child_ordinals: Box::new([]),
    };
    assert_eq!(
        service.count_matching_children(&ctx, root, &spec),
        ChildCountOutcome::Count(1.into())
    );
    let mut regs = [root; MAX_PATTERN_REGS];
    let guards = [PatternGuard::RegNe(PrefixReg(0), PrefixReg(1))];
    assert_eq!(
        service.eval_pattern_guards(&ctx, &guards, &[], &regs),
        EvalOutcome::NoMatch
    );
    regs[1] = token;
    assert_eq!(
        service.eval_pattern_guards(&ctx, &guards, &[], &regs),
        EvalOutcome::Match
    );
    let pattern = child_pattern(child);
    assert_eq!(
        service
            .select_rarest_anchor(&pattern, &[], PrefixEpoch(1), Presence::Present, &[])
            .map(|choice| choice.count),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(
        service
            .select_rarest_anchor(
                &pattern,
                &[],
                PrefixEpoch(1),
                Presence::Present,
                &[1.into()]
            )
            .map(|choice| choice.count),
        Ok(Count::from(1_usize))
    );
    check_anchor_ranking(service, pattern);
}

fn check_anchor_ranking(
    service: &impl PrefixMatchServicePort<Kit = Recorder>,
    mut pattern: TreePattern,
) {
    let single = service
        .select_rarest_anchor(
            &pattern,
            &[],
            PrefixEpoch(1),
            Presence::Present,
            &[1.into()],
        )
        .unwrap();
    assert_eq!(
        AnchorSummary::from(&single),
        AnchorSummary(PrefixReg(0), 1.into(), true)
    );
    // Fewer postings take priority. Only equal counts defer to branching cost.
    pattern.nodes = Box::from([pattern.nodes[0].clone(), pattern.nodes[0].clone()]);
    pattern.anchors = Box::from([
        AnchorPlan {
            anchor: PrefixReg(0),
            hops: Box::new([]),
            branch_weight: AnchorWeight(2),
        },
        AnchorPlan {
            anchor: PrefixReg(1),
            hops: Box::new([]),
            branch_weight: AnchorWeight(1),
        },
    ]);
    for (postings, expected) in [
        (
            [1.into(), 3.into()],
            AnchorSummary(PrefixReg(0), 1.into(), true),
        ),
        (
            [3.into(), 3.into()],
            AnchorSummary(PrefixReg(1), 3.into(), true),
        ),
    ] {
        let choice = service
            .select_rarest_anchor(&pattern, &[], PrefixEpoch(1), Presence::Present, &postings)
            .unwrap();
        assert_eq!(AnchorSummary::from(&choice), expected);
    }
}

fn child_pattern(child: NodeCheck) -> TreePattern {
    TreePattern {
        nodes: Box::from([child]),
        axes: Box::new([]),
        guards: Box::new([]),
        checks: Box::new([]),
        child_counts: Box::new([]),
        anchors: Box::from([AnchorPlan {
            anchor: PrefixReg(0),
            hops: Box::new([]),
            branch_weight: AnchorWeight(1),
        }]),
        emit_regs: Box::from([PrefixReg(0)]),
        upstream_text_kinds: Box::new([]),
        upstream_text_fields: Box::new([]),
        rhs_text_kinds: Box::new([]),
        rhs_text_fields: Box::new([]),
        upstream_all_spans: Presence::Absent,
        rhs_all_spans: Presence::Absent,
    }
}

fn token_check() -> NodeCheck {
    NodeCheck {
        required_kinds: Box::from([LiteralWord(102)]),
        condition: PrefixCondition::Always,
        field: FieldCondition::default(),
        must_have_parent: Presence::Present,
        reads_base_text: Presence::Present,
        needs_text: Presence::Present,
        needs_span: Presence::Absent,
        seed: None,
    }
}

#[test]
fn deferred_out_of_range_text_fault_is_identical_only_on_read() {
    let mut tree = crate::run_factory::empty_tree();
    let source = OpenFileBytes::from(b"x".as_slice());
    let mut faults = Vec::new();
    for demand in [TokenDemand::WithTokens, TokenDemand::NodesOnly] {
        let sink = tree.projected_writer(3.into(), demand, 1.into());
        sink.enter_node(1.into(), 0.into(), 0.into());
        sink.token(2.into(), 0.into(), 0.into(), 2.into());
        sink.leave_node(1.into());
        let read = sink.materialize_tokens([TokenProjection {
            parent: 0.into(),
            ordinal: 0.into(),
            kind: 2.into(),
            field: 0.into(),
            span: ByteSpan {
                start: 0.into(),
                end: 2.into(),
            },
            text: TokenText::AsWritten,
        }]);
        let reader = super::factory::new(Off, read.lookup().clone());
        assert_eq!(
            reader.resolve_text(read.as_ref(), source, 1.into(), TextCarriage::Omitted),
            Ok([].as_slice().into())
        );
        let mut carriage = [TextCarriage::Omitted; 3];
        assert_eq!(
            reader.validate_text_span(read.as_ref(), source, &carriage, 1.into()),
            Ok(())
        );
        carriage[2] = TextCarriage::Carries;
        assert_eq!(
            reader.validate_text_span(read.as_ref(), source, &carriage, 1.into()),
            Err(OperatorFault::InvalidSpan)
        );
        let error = reader
            .resolve_text(read.as_ref(), source, 1.into(), TextCarriage::Carries)
            .expect_err("read outside source");
        assert_eq!(error, OperatorFault::InvalidSpan);
        faults.push(error.to_string().into_bytes());
    }
    assert_eq!(faults, [b"invalid span", b"invalid span"]);
}
