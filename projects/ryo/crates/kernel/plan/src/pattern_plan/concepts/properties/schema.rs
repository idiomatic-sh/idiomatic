//! Pure `TryFrom` lowering of binding-local `NodeProperty` predicates into `StructuralTest`s.
mod tests;

use self::tests::apply_one_property;
pub(in crate::pattern_plan) use self::tests::{ResolvedTupleSet, ResolvedWordSet};
use crate::pattern_plan::types::{MatchElement, PatternFault, StructuralMatch};
use rustc_hash::FxHashSet;
use ryo_relations::description::types::KindVocabulary;
use ryo_ryoql::pattern::types::{ConstDefinition, NodeProperty};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// Shared compile-time context for lowering binding-local properties.
pub(in crate::pattern_plan) struct PropertyEnv<'a> {
    /// Vocabulary supplying kind and operator spellings.
    pub(in crate::pattern_plan) vocabulary: &'a KindVocabulary,
    /// Boundary between grammar nodes and lexical tokens.
    pub(in crate::pattern_plan) node_count: Count,
    /// Declared `const` string-set aliases in this rule.
    pub(in crate::pattern_plan) consts: &'a [ConstDefinition],
    /// Allocated dense capture slots for resolving outer join targets.
    pub(in crate::pattern_plan) names: &'a [WordText],
    /// Self-match alias map (`alias -> canonical`).
    pub(in crate::pattern_plan) aliases: &'a BTreeMap<WordText, WordText>,
    /// Currently visible enclosing and earlier positive sibling capture names.
    pub(in crate::pattern_plan) visible: &'a FxHashSet<WordText>,
}

/// Whether a shape targets only lexical tokens (disallowing node-only `op` predicates).
#[derive(Clone, Copy, PartialEq, Eq)]
enum ShapeTokenKind {
    /// Shape matches only lexical tokens.
    TokenOnly,
    /// Shape may match grammar nodes or lines/files.
    NonToken,
}

/// Proof that all local properties on a `StructuralMatch` have been validated and attached.
pub(in crate::pattern_plan) struct AppliedProperties;

impl TryFrom<(&PropertyEnv<'_>, &[NodeProperty], &mut StructuralMatch)> for AppliedProperties {
    type Error = PatternFault;

    fn try_from(
        (env, properties, shape): (&PropertyEnv<'_>, &[NodeProperty], &mut StructuralMatch),
    ) -> Result<Self, Self::Error> {
        let token_kind = if shape.element == MatchElement::Token
            || (!shape.kinds.is_empty()
                && shape
                    .kinds
                    .iter()
                    .all(|kind| usize::from(u16::from(*kind)) >= usize::from(env.node_count)))
        {
            ShapeTokenKind::TokenOnly
        } else {
            ShapeTokenKind::NonToken
        };
        for test in properties {
            apply_one_property(env, test, shape, token_kind)?;
        }
        Ok(Self)
    }
}
