//! Checked publication of one provider dictionary.

/// State of the selected word slot. A vacant slot permits exactly one publication.
#[must_use = "publish the map when the word slot is vacant"]
#[derive(Debug)]
pub enum WordBindingSlot<Write> {
    /// The original map must be reused.
    Bound,
    /// Finish the first binding before using the frame again.
    Vacant(Write),
}
