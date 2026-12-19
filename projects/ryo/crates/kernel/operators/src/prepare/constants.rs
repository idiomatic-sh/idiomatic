//! Wire names and static stop-flag masks observed at the prepare boundary.
use crate::prepare::types::StopFlags;
use crate::run::types::{OperatorsCount, OperatorsPoint};

/// Binding a logical program.
pub(super) const PREPARE: OperatorsPoint = OperatorsPoint::Prepare;

/// Number of logical nodes presented for binding.
pub(super) const ROWS_IN: OperatorsCount = OperatorsCount::RowsIn;

/// Number of bound nodes returned.
pub(super) const ROWS_OUT: OperatorsCount = OperatorsCount::RowsOut;

/// Node is a `Select` whose condition can prove emptiness via absent `TreeForm::Elements` kinds.
pub(crate) const STOP_FLAG_KIND: StopFlags = StopFlags(1_u8 << 0_u32);

/// Node is a `Select` whose condition has a row-free conjunct testable by `file_rejection`.
pub(crate) const STOP_FLAG_FILE: StopFlags = StopFlags(1_u8 << 1_u32);

/// Node is a `Select` whose condition can prove emptiness via absent fields or filled fact words.
pub(crate) const STOP_FLAG_FACT_WORDS: StopFlags = StopFlags(1_u8 << 2_u32);

/// Node is a non-tree `Base` over a direct relation whose already-filled emptiness stops it.
pub(crate) const STOP_FLAG_BASE_FACT: StopFlags = StopFlags(1_u8 << 3_u32);

/// Minimum static unique-DAG subgraph weight required before probing a shared node privately.
pub(crate) const SHARED_PROBE_MIN_WEIGHT: u16 = 48;

/// Maximum driving row count allowed before probing a shared node privately.
pub(crate) const SHARED_PROBE_MAX_DRIVER_ROWS: usize = 32;

/// Maximum fanout consumer count allowed before refusing private un-memoized probing of a shared node.
pub(crate) const SHARED_PROBE_MAX_CONSUMERS: usize = 4;

/// Minimum closed partition-keyed subgraph size required to qualify as a heavy pushdown target.
pub(crate) const HEAVY_PARTITION_MIN_NODES: usize = 12;
