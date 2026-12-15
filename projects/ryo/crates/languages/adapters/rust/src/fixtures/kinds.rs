//! How each kind of the language's trees is shown: the source whose tree holds it, or the reason no relation reads it.
use super::contract::{KindName, KindSample, Sample};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;

mod extra;
mod node;
mod token;

/// Every kind, in the order of their numbers, with how the language shows it.
pub(super) fn shown() -> Vec<KindSample> {
    syntax_types::kinds()
        .map(|kind| KindSample {
            kind: KindName(format!("{kind:?}").into()),
            bits: syntax_types::kind_bits(kind),
            sample: sample(kind),
        })
        .collect()
}

/// How the language shows a kind of its trees.
#[must_use = "returns the demonstration snippet or unread reason for a kind"]
pub(crate) const fn sample(kind: Kind) -> Sample {
    match kind {
        Kind::Node(node) => node::sample(node),
        Kind::Token(token) => token::sample(token),
        Kind::Extra(extra) => extra::sample(extra),
    }
}
