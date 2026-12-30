//! Streaming input, document distribution and transactional output.
#![forbid(unsafe_code)]

pub mod batch;
pub mod interface;

pub mod outbound {
    pub mod events {
        pub mod adapters {
            pub mod json;
        }
    }
    pub mod findings {
        pub mod adapters {
            pub mod journal;
        }
    }
}
