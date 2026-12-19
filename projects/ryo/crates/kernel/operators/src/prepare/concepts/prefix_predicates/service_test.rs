//! Unit proofs for `prefix_predicates::service` compilation, kind extraction, and byte evaluation.
#![cfg(test)]
use super::interface::PrefixPredicatesServicePort;
use crate::compare::types::{Comparator, LiteralWord, PredicateOutcome, Scalar};
use crate::prepare::concepts::prefix::schema::PrefixColMap;
use crate::prepare::concepts::prefix::schema::ResidualFilter;
use crate::prepare::concepts::prefix::schema::{CompiledExpr, KindConstraint, PrefixCompiler};
use crate::prepare::concepts::prefix::types::ConditionNeeds;
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::{
    BytePredicate, PrefixAtom, PrefixCondition, PrefixOutCol, PrefixPatternBytes,
    PrefixPhysicalCol, PrefixPredicateId, PrefixReg,
};
use crate::run::concepts::prefix_match::types::ByteOutcome;
use crate::run::concepts::prefix_match::types::ByteTest;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use regex::bytes::Regex;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::types::{CellKind, CellWord};
use ryo_tree::tree_read::types::Presence;

#[test]
fn compiles_kind_and_text_predicates_and_evaluates_directly_on_bytes() {
    let fixture_words = crate::kernel_fixture::symbols(Off);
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
    let expr = Option::from(super::factory::new(Off).compile_register(
        &scalar,
        PrefixReg(0),
        PrefixColMap::Single(&cols),
        &dict,
        &mut compiler,
        Presence::Present,
    ))
    .expect("compiled");
    let KindConstraint::Only(kinds) = KindConstraint::from((&expr, Presence::Present)) else {
        panic!("expected finite kind constraint");
    };
    assert_eq!(kinds, vec![LiteralWord(u64::from(kind_word))]);
    let simplified = Option::<PrefixCondition>::from(ResidualFilter(expr, kinds.as_slice()))
        .expect("simplified");
    let needs = ConditionNeeds::from(&simplified);
    assert_eq!(needs.text, Presence::Present);
    assert_eq!(needs.span, Presence::Absent);
    assert_eq!(compiler.predicates.len(), 1_usize);
    assert_eq!(
        ByteOutcome::from(ByteTest(
            &compiler.predicates[0],
            b"alpha".as_slice().into()
        ))
        .0,
        PredicateOutcome::Holds
    );
    assert_eq!(
        ByteOutcome::from(ByteTest(&compiler.predicates[0], b"beta".as_slice().into())).0,
        PredicateOutcome::Fails
    );
    assert_eq!(
        ByteOutcome::from(ByteTest(
            &BytePredicate::StartsWith(PrefixPatternBytes(b"pre_".to_vec().into())),
            b"pre_ok".as_slice().into()
        ))
        .0,
        PredicateOutcome::Holds
    );
    assert_eq!(
        ByteOutcome::from(ByteTest(
            &BytePredicate::EndsWith(PrefixPatternBytes(b"_end".to_vec().into())),
            b"ok_end".as_slice().into()
        ))
        .0,
        PredicateOutcome::Holds
    );
    let trivial = Option::<PrefixCondition>::from(ResidualFilter(
        CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(u64::from(kind_word))))
            & CompiledExpr::True,
        kinds.as_slice(),
    ));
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
    let mut compiler = PrefixCompiler::default();
    let dictionary = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let flag = |word: u64| Scalar::Value(CellKind::Flag, word.into());
    assert_eq!(
        owner.compile_register(
            &flag(1),
            PrefixReg(0),
            PrefixColMap::Single(&[]),
            &dictionary,
            &mut compiler,
            Presence::Absent
        ),
        Lowering::Compiled(CompiledExpr::True)
    );
    assert_eq!(
        owner.compile_register(
            &flag(2),
            PrefixReg(0),
            PrefixColMap::Single(&[]),
            &dictionary,
            &mut compiler,
            Presence::Absent
        ),
        Lowering::Declined
    );
    let regex = Regex::new("token").unwrap();
    let other = Regex::new("word").unwrap();
    let first = Lowering::Compiled(PrefixPredicateId(0));
    let second = Lowering::Compiled(PrefixPredicateId(1));
    assert_eq!(owner.intern_span_regex(&mut compiler, &regex), first);
    assert_eq!(owner.intern_span_regex(&mut compiler, &regex), first);
    assert_eq!(compiler.predicates.len(), 1);
    assert_eq!(owner.intern_span_regex(&mut compiler, &other), second);
    assert_eq!(owner.intern_span_regex(&mut compiler, &regex), first);
    assert_eq!(compiler.predicates.len(), 2);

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
