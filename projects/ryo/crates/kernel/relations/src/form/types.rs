//! Recording points of the typed projector.
/// A complete drain of buffered rows and partial reports.
#[derive(strum::IntoStaticStr)]
pub(super) enum ProjectionPoint {
    /// Project a typed batch to ordered words and partials.
    #[strum(serialize = "relations.form.project")]
    Batch,
}
