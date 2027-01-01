//! Operator-field token-edge specialization into node-local `StructuralTest::Tag` constraints.

use super::super::types::OpFieldNav;
use crate::pattern_plan::constants as words;
use crate::pattern_plan::types::{
    CaptureMode, EdgePath, MatchElement, Navigation, PatternFault, Seal, StructuralMatch,
    StructuralTest,
};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_relations::description::types::{KindBits, KindVocabulary};

/// Look up the vocabulary's `op` field navigation once per clause.
pub(super) fn find_op_navigation(vocabulary: &KindVocabulary) -> Result<OpFieldNav, PatternFault> {
    match vocabulary
        .fields
        .iter()
        .position(|field| field.as_ref() == words::OP)
    {
        Some(index) => {
            let Ok(code) = u16::try_from(index) else {
                return Err(PatternFault::Element);
            };
            Ok(OpFieldNav::Field(Navigation::Field(code.into())))
        }
        None => Ok(OpFieldNav::Absent),
    }
}

/// Intersect or insert an operator tag constraint at the cheapest-first front tier of `tests`.
pub(super) fn refine_tag(tests: &mut Vec<StructuralTest>, wanted: &[KindBits]) {
    if let Some(StructuralTest::Tag(tags)) = tests
        .iter_mut()
        .find(|constraint| matches!(constraint, StructuralTest::Tag(_)))
    {
        let mut allowed: FxHashSet<KindBits> =
            FxHashSet::with_capacity_and_hasher(wanted.len(), FxBuildHasher);
        allowed.extend(wanted.iter().copied());
        tags.retain(|kind| allowed.get(kind).is_some());
    } else {
        tests.insert(0_usize, StructuralTest::Tag(Vec::from(wanted)));
    }
}

/// Specialize `op` field token edges on `shape` into operator tag tests.
pub(super) fn specialize_op_tags(
    op_nav: OpFieldNav,
    shape: &mut StructuralMatch,
) -> Result<(), PatternFault> {
    if let OpFieldNav::Field(op) = op_nav {
        shape.edges.retain(|edge| {
            if edge.navigation != op
                || edge.through != EdgePath::Direct
                || !matches!(edge.seal, Seal::Exists | Seal::First | Seal::Last)
                || edge.target.element != MatchElement::Token
                || edge.target.kinds.is_empty()
            {
                return true;
            }
            refine_tag(&mut shape.tests, edge.target.kinds.as_slice());
            edge.target.capture != CaptureMode::Local
                || !edge.target.tests.is_empty()
                || !edge.target.edges.is_empty()
        });
    }
    if shape
        .tests
        .iter()
        .any(|test| matches!(test, StructuralTest::Tag(tags) if tags.is_empty()))
    {
        return Err(PatternFault::Element);
    }
    Ok(())
}
