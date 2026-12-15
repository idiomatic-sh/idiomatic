//! The types of the `conditions` concept: plain data, public fields and derives, with no constructor and no inherent impl.
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::ops::Deref;

/// A platform condition as Cargo shows it: a triple as it is, a `cfg(...)` expression with one space after a comma and around an `=`; empty when there is none.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct PlatformCondition(pub Box<str>);

impl Deref for PlatformCondition {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Display for PlatformCondition {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(&self.0)
    }
}

/// Resolve platforms with the project worker and path request store.
#[derive(Debug)]
pub(crate) struct PlatformBatch<I, P> {
    /// Fulfils pending platform requests.
    pub(crate) paths: P,
    /// Instruments selected by the provider.
    pub(crate) instruments: I,
}
