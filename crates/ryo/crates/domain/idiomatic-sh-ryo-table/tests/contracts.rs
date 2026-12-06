//! Public table behavior exercised as an external caller.
#![cfg(test)]
use ryo_table as subject;
// Executable table contracts.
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
    include!("support/mod.rs");
    pub(crate) mod row_lookup {
        pub(crate) mod builder;
    }
}
