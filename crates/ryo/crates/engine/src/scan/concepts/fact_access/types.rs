//! Zero-sized uninhabited fact source for the no-lend path.

/// Zero-sized uninhabited fact provider used on the no-lend path instead of `dyn FactSource`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoFactSource;
