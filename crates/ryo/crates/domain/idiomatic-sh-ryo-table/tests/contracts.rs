//! Executable table contracts.
#![cfg(test)]
mod suites {
    mod row_lookup {
        mod contract;
    }
    mod store_factory {
        mod contract;
    }
    mod table {
        mod contract;
    }
}
mod support {
    pub(crate) mod store_factory {
        pub(crate) mod fake;
    }
    pub(crate) mod tables {
        pub(crate) mod fake;
    }
}
