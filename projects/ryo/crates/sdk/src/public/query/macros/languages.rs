//! Declarative macro composing any number of language providers without `dyn` or arity caps.

/// Compose one or more language provider references into a static heterogeneous provider group
/// accepted by [`crate::factory::new`].
///
/// ```ignore
/// let client = ryo::factory::new(settings, ryo::languages![&rust, &toml, &python]);
/// ```
#[macro_export]
macro_rules! languages {
    ($single:expr $(,)?) => {
        $single
    };
    ($first:expr, $($rest:expr),+ $(,)?) => {
        ($first, $crate::languages![$($rest),+])
    };
}
