//! A reader borrows the selected policy and both sets of aligned key columns.
/// A worker has no live columns until the antijoin opens its projections.
#[derive(Clone, Copy, Debug, Default)]
pub struct CompositeProbeReader<Keys = ()>(pub(crate) Keys);

impl<'a, P, L, R> From<(&'a P, &'a [L], &'a [R])>
    for CompositeProbeReader<(&'a P, &'a [L], &'a [R])>
{
    fn from(keys: (&'a P, &'a [L], &'a [R])) -> Self {
        Self(keys)
    }
}
