//! Recording points of the typed projector.
/// Measure projection independently of input and consumer work.
#[derive(strum::IntoStaticStr)]
pub(super) enum ProjectionPoint {
    /// Project one row or partial report when the caller requests it.
    #[strum(serialize = "relations.form.project")]
    Entry,
}
