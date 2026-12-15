//! Explicit dependencies chosen for each program role.
/// Constructor inputs for the load service.
#[derive(Debug)]
pub struct LoadParts<R, L, P, V, C, D, I> {
    /// Rule parser.
    pub parse: R,
    /// Planner for rule lowering and merging.
    pub lower: L,
    /// Operator graph compiler.
    pub prepare: P,
    /// Term vocabulary.
    pub terms: V,
    /// Catalog of built-in relations.
    pub catalog: C,
    /// Dictionary operations.
    pub dictionaries: D,
    /// Recorder shared by the selected graph.
    pub instruments: I,
}
/// Constructor inputs for the bind service.
#[derive(Debug)]
pub struct BindParts<L, P, C, D, I> {
    /// Planner for rule lowering and merging.
    pub lower: L,
    /// Operator graph compiler.
    pub prepare: P,
    /// Catalog of built-in relations.
    pub catalog: C,
    /// Dictionary operations.
    pub dictionaries: D,
    /// Recorder shared by the selected graph.
    pub instruments: I,
}
/// Constructor inputs for the snapshot service.
#[derive(Debug)]
pub struct SnapshotParts<P, D, I> {
    /// Prepared plan codec.
    pub plan_codec: P,
    /// Dictionary operations.
    pub dictionaries: D,
    /// Recorder shared by the selected graph.
    pub instruments: I,
}

impl<R, L, P, V, C, D, I> AsRef<I> for LoadParts<R, L, P, V, C, D, I> {
    fn as_ref(&self) -> &I {
        &self.instruments
    }
}

impl<L, P, C, D, I> AsRef<I> for BindParts<L, P, C, D, I> {
    fn as_ref(&self) -> &I {
        &self.instruments
    }
}

impl<P, D, I> AsRef<I> for SnapshotParts<P, D, I> {
    fn as_ref(&self) -> &I {
        &self.instruments
    }
}
