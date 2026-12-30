use std::io;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Span {
    pub start: u64,
    pub end: u64,
}

/// All uses of a projected value within a scope share one decision.
#[derive(Clone, Copy)]
pub struct Group(pub u32);

/// Per-document transaction. Drop discards uncommitted candidates on any input failure.
pub trait FindingsOutboundPort {
    fn reserve(&mut self) -> io::Result<Group>;
    fn approve(&mut self, group: Group);
    fn stage(&mut self, query: u32, span: Span, group: Option<Group>) -> io::Result<()>;
    /// Each staged selector can publish to several independently guarded rules.
    fn commit<'a>(
        self,
        admitted: &[bool],
        rules: &[&str],
        outputs: impl Fn(usize) -> &'a [u32],
    ) -> io::Result<()>;
}
