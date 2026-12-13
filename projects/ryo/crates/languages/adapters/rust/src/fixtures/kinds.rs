//! How each kind of the language's trees is shown: the source whose tree holds it, or the reason no relation reads it.

use super::contract::{KindName, KindSample, Sample};
use crate::domain::syntax::service::{kind_bits, kinds};
use crate::domain::syntax::types::Kind;

mod extra;
mod node;
mod token;

/// Every kind, in the order of their numbers, with how the language shows it.
pub(super) fn shown() -> Vec<KindSample> {
    kinds()
        .map(|kind| KindSample {
            kind: KindName(format!("{kind:?}").into()),
            bits: kind_bits(kind),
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

/// Record grammar operations independently of the provider's normal decoder.
#[derive(Clone, Default)]
pub(crate) struct GrammarProbe {
    /// Conversions from kinds to file-tree codes.
    pub(crate) encoded: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// Conversions from codes to kinds.
    pub(crate) decoded: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// Complete vocabulary requests.
    pub(crate) names: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl crate::domain::syntax::interface::Syntax for GrammarProbe {
    fn bits(&self, kind: Kind) -> ryo_language::KindBits {
        let _previous = self
            .encoded
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        kind_bits(kind)
    }

    fn kind(&self, bits: ryo_language::KindBits) -> Kind {
        let _previous = self
            .decoded
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        crate::domain::syntax::service::kind_of(bits)
    }

    fn names(&self) -> ryo_language::WalkKinds {
        let _previous = self
            .names
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        crate::domain::syntax::service::kind_names(&super::contract::QuietKit)
    }
}
