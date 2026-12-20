//! Static provider-wiring macro for linking official Ryo language crates without importing
//! internal Ryo DI crates.

/// Wires an official Ryo language provider factory (`ryo_<lang>::factory::new`) against a
/// [`crate::query::ProviderWiring`] bundle using one of the standard role shapes, with zero
/// trait objects and no internal Ryo imports required at the call site.
#[macro_export]
macro_rules! connect_provider {
    ($roles:ident, $wiring:expr, $factory:path) => {
        $crate::connect_provider!(@wire $roles, $wiring, $factory)
    };
    ($roles:ident, $wiring:expr, $settings:expr, $factory:path) => {
        $crate::connect_provider!(@wire $roles, $wiring, $factory, settings = $settings)
    };
    (@wire $roles:ident, $wiring:expr, $factory:path $(, $arg:ident = $settings:expr)?) => {{
        let w = $wiring;
        $(let $arg = $settings;)?
        let project_w = w.clone();
        let worker_w = w.clone();
        let deps = w.project_service(
            move || project_w.project_dependencies(),
            move |observer| worker_w.with_kit(observer).$roles($($arg.clone())?),
        );
        $factory(
            deps,
            w.dictionaries().clone(),
            w.cells(),
            w.catalog(),
            w.description(),
            &w.registrar(),
        )
    }};
}
