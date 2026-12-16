//! Unit proofs for `prefix_predicates::service` compilation, kind extraction, and byte evaluation.
#![cfg(test)]
use super::interface::PrefixPredicatesServicePort;
use super::service;
use crate::compare::types::{Comparator, LiteralWord, PredicateOutcome, Scalar};
use crate::prepare::concepts::prefix::schema::{CompiledExpr, KindConstraint, PrefixCompiler};
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::{
    BytePredicate, PrefixAtom, PrefixCondition, PrefixOutCol, PrefixPatternBytes,
    PrefixPhysicalCol, PrefixReg,
};
use crate::run::concepts::prefix_match::types::ByteTest;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::types::{CellKind, CellWord};
use ryo_tree::tree_read::types::Presence;

#[test]
fn compiles_kind_and_text_predicates_and_evaluates_directly_on_bytes() {
    let fixture_words = ryo_symbols::factory::new(Off);
    let mut dict = fixture_words.layer(&FrozenDictionary::default());
    let kind_id = fixture_words.intern(&mut dict, b"ident".as_slice().into());
    let text_id = fixture_words.intern(&mut dict, b"alpha".as_slice().into());
    let cols = [
        PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id),
        PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Kind),
        PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Text),
    ];
    let kind_word = CellWord::from(u64::from(u32::from(kind_id)));
    let text_word = CellWord::from(u64::from(u32::from(text_id)));
    let scalar = Scalar::And(
        Box::new(Scalar::Compare(
            Comparator::Equal,
            Box::new(Scalar::Column(0.into(), 1.into(), CellKind::Symbol)),
            Box::new(Scalar::Value(CellKind::Symbol, kind_word)),
        )),
        Box::new(Scalar::Compare(
            Comparator::Equal,
            Box::new(Scalar::Column(0.into(), 2.into(), CellKind::Symbol)),
            Box::new(Scalar::Value(CellKind::Symbol, text_word)),
        )),
    );
    let mut compiler = PrefixCompiler::default();
    let expr = service::compile_scalar(&scalar, &cols, &dict, &mut compiler, Presence::Present)
        .expect("compiled");
    let KindConstraint::Only(kinds) = service::extract_kinds(&expr, Presence::Present) else {
        panic!("expected finite kind constraint");
    };
    assert_eq!(kinds, vec![LiteralWord(u64::from(kind_word))]);
    let simplified = service::simplify_for_kinds(expr, &kinds).expect("simplified");
    let needs = service::condition_needs(&simplified);
    assert_eq!(needs.text, Presence::Present);
    assert_eq!(needs.span, Presence::Absent);
    assert_eq!(compiler.predicates.len(), 1_usize);
    assert_eq!(
        PredicateOutcome::from(ByteTest(
            &compiler.predicates[0],
            b"alpha".as_slice().into()
        )),
        PredicateOutcome::Holds
    );
    assert_eq!(
        PredicateOutcome::from(ByteTest(&compiler.predicates[0], b"beta".as_slice().into())),
        PredicateOutcome::Fails
    );
    assert_eq!(
        PredicateOutcome::from(ByteTest(
            &BytePredicate::StartsWith(PrefixPatternBytes(b"pre_".to_vec().into())),
            b"pre_ok".as_slice().into()
        )),
        PredicateOutcome::Holds
    );
    assert_eq!(
        PredicateOutcome::from(ByteTest(
            &BytePredicate::EndsWith(PrefixPatternBytes(b"_end".to_vec().into())),
            b"ok_end".as_slice().into()
        )),
        PredicateOutcome::Holds
    );
    let trivial = service::simplify_for_kinds(
        service::and_expr(
            CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(u64::from(kind_word)))),
            CompiledExpr::True,
            Presence::Absent,
        ),
        &kinds,
    );
    assert_eq!(trivial, Some(PrefixCondition::Always));
}

#[test]
fn bind_kinds_refuses_empty_dispatch_and_false_residuals() {
    let kit = Recorder::default();
    let owner = super::factory::new(kit.clone());
    check(&owner);
    let recording = kit.snapshot().unwrap();
    let point = &recording.threads[&std::thread::current().id()].points["ryo_operators::prepare::concepts::prefix_predicates::service::bind_kinds"];
    assert_eq!(point.calls, 3);
    assert_eq!(point.outcomes["Declined"], 2);
    assert_eq!(point.outcomes["Bound"], 1);
}

fn check(owner: &impl PrefixPredicatesServicePort) {
    let kind = CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(7)));
    let kinds = [LiteralWord(7)];
    assert_eq!(owner.bind_kinds(&kind, &[]), Lowering::Declined);
    assert_eq!(
        owner.bind_kinds(&CompiledExpr::False, &kinds),
        Lowering::Declined
    );
    assert_eq!(
        owner.bind_kinds(&kind, &kinds),
        Lowering::Compiled(PrefixCondition::Always)
    );
}
