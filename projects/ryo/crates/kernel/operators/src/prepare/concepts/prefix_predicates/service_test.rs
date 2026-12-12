//! Unit proofs for `prefix_predicates::service` compilation, kind extraction, and byte evaluation.
#![cfg(test)]

use super::service::{
    and_expr, compile_scalar, condition_needs, eval_predicate, extract_kinds, simplify_for_kinds,
};
use crate::compare::types::{Comparator, LiteralWord, PredicateOutcome, Scalar};
use crate::prepare::concepts::prefix::schema::{CompiledExpr, KindConstraint, PrefixCompiler};
use crate::prepare::concepts::prefix::types::{
    BytePredicate, PrefixAtom, PrefixCondition, PrefixOutCol, PrefixPatternBytes,
    PrefixPhysicalCol, PrefixReg,
};
use ryo_symbols::{FrozenDictionary, Intern as _};
use ryo_table::{CellKind, CellWord};
use ryo_tree::Presence;

#[test]
fn compiles_kind_and_text_predicates_and_evaluates_directly_on_bytes() {
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let kind_id = dict.intern(b"ident".as_slice().into());
    let text_id = dict.intern(b"alpha".as_slice().into());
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
    let expr =
        compile_scalar(&scalar, &cols, &dict, &mut compiler, Presence::Present).expect("compiled");
    let KindConstraint::Only(kinds) = extract_kinds(&expr, Presence::Present) else {
        panic!("expected finite kind constraint");
    };
    assert_eq!(kinds, vec![LiteralWord(u64::from(kind_word))]);
    let simplified = simplify_for_kinds(expr, &kinds).expect("simplified");
    let needs = condition_needs(&simplified);
    assert_eq!(needs.text, Presence::Present);
    assert_eq!(needs.span, Presence::Absent);
    assert_eq!(compiler.predicates.len(), 1_usize);
    assert_eq!(
        eval_predicate(&compiler.predicates[0], b"alpha".as_slice().into()),
        PredicateOutcome::Holds
    );
    assert_eq!(
        eval_predicate(&compiler.predicates[0], b"beta".as_slice().into()),
        PredicateOutcome::Fails
    );
    assert_eq!(
        eval_predicate(
            &BytePredicate::StartsWith(PrefixPatternBytes(b"pre_".to_vec().into())),
            b"pre_ok".as_slice().into()
        ),
        PredicateOutcome::Holds
    );
    assert_eq!(
        eval_predicate(
            &BytePredicate::EndsWith(PrefixPatternBytes(b"_end".to_vec().into())),
            b"ok_end".as_slice().into()
        ),
        PredicateOutcome::Holds
    );
    let trivial = simplify_for_kinds(
        and_expr(
            CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(u64::from(kind_word)))),
            CompiledExpr::True,
            Presence::Absent,
        ),
        &kinds,
    );
    assert_eq!(trivial, Some(PrefixCondition::Always));
}
