//! Public dictionary contracts.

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
