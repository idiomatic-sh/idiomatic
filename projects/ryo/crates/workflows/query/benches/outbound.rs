//! Outbound port adapter replay modules.
pub(crate) mod cache {
    //! Cache adapter replays.
    pub(crate) mod discard;
    pub(crate) mod file;
    pub(crate) mod memory;
}
pub(crate) mod corpus {
    //! Corpus adapter replays.
    pub(crate) mod ignore;
    pub(crate) mod memory;
}
pub(crate) mod load;
pub(crate) mod memory;
pub(crate) mod path_globs;
pub(crate) mod query_headings;
pub(crate) mod refusal;
pub(crate) mod scheduler {
    //! Scheduler adapter replays.
    pub(crate) mod rayon_over;
    pub(crate) mod sequential;
}
pub(crate) mod session_report {
    //! Session report adapter replays.
    pub(crate) mod check_session_line;
    pub(crate) mod node_counters_event;
    pub(crate) mod off;
}
