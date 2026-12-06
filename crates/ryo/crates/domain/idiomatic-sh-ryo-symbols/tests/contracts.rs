//! Public dictionary contracts.
#![cfg(test)]
#![expect(
    clippy::inline_modules,
    reason = "native modules connect the package's prescribed Cargo suite and support paths"
)]

mod support {
    pub(crate) mod intern {
        pub(crate) mod builder;
        pub(crate) mod fake;
    }
}
mod suites {
    mod intern {
        mod contract;
    }
    mod lookup {
        mod contract;
    }
}
