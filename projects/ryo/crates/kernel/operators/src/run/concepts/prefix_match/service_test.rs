//! Unit proofs for `run::concepts::prefix_match::service` span/text resolution and condition eval.
#![cfg(test)]

use super::service::{SpanBytes, eval_condition, resolve_span};
use crate::compare::types::LiteralWord;
use crate::prepare::concepts::prefix::types::{
    BytePredicate, PrefixAtom, PrefixCondition, PrefixPatternBytes, PrefixPredicateId,
};
use crate::run::concepts::prefix_match::interface::AnchorSelection as _;
use crate::run::concepts::prefix_match::service::PrefixPass;
use crate::run::concepts::prefix_match::types::EvalOutcome;
use crate::run::concepts::resources::types::OpenFileBytes;
use crate::run::types::TextCarriage;
use ryo_tree::{
    tree_events::interface::TreeEventsServicePort as _,
    tree_read::interface::TreeReadServicePort as _,
};

#[test]
fn resolve_text_respects_carriage_and_decoded_override() {
    let mut tree = crate::builder::empty_tree();
    let sink = tree.writer(4.into());
    sink.enter_node(1.into(), 0.into(), 0.into());
    sink.decoded_token(2.into(), 0.into(), 0.into(), 3.into(), "dec".into());
    sink.leave_node(3.into());
    let read = sink.finished();

    let omitted = PrefixPass::new(&instrumentation::Off, read.lookup())
        .resolve_text(
            read.as_ref(),
            OpenFileBytes::from(b"raw".as_slice()),
            1.into(),
            TextCarriage::Omitted,
        )
        .expect("omitted");
    assert_eq!(<&[u8]>::from(omitted), b"");
    let decoded = PrefixPass::new(&instrumentation::Off, read.lookup())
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
fn eval_condition_signals_fallback_on_missing_text_or_invalid_span() {
    let preds = [BytePredicate::Eq(PrefixPatternBytes(Box::from(*b"abc")))];
    let text_cond = PrefixCondition::All(Box::from([PrefixAtom::Text(PrefixPredicateId(0))]));
    assert_eq!(
        eval_condition(&text_cond, &preds, LiteralWord(1), None, SpanBytes::NoSpan),
        EvalOutcome::Fallback
    );
    let span_cond = PrefixCondition::All(Box::from([PrefixAtom::SpanRegex(PrefixPredicateId(0))]));
    assert_eq!(
        eval_condition(
            &span_cond,
            &preds,
            LiteralWord(1),
            Some(b"abc".as_slice().into()),
            SpanBytes::Invalid
        ),
        EvalOutcome::Fallback
    );
    let mut tree = crate::builder::empty_tree();
    let sink = tree.writer(4.into());
    sink.enter_node(1.into(), 0.into(), 0.into());
    sink.leave_node(99.into());
    let read = sink.finished();
    assert!(matches!(
        resolve_span(
            read.as_ref(),
            OpenFileBytes::from(b"hi".as_slice()),
            0.into()
        ),
        SpanBytes::Invalid
    ));
}
