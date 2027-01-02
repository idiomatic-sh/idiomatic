//! Heap allocation benchmark for `VerificationService::check_parser_invariants` on empty sample rejection.

use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_parser::parser::interface::{ParserServicePort, ParserSessionServicePort};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::types::{BufferCapacity, ParsedTree, ParserSource};
use ryo_parser::verification::errors::ContractError;
use ryo_parser::verification::interface::VerificationServicePort as _;
use ryo_parser::verification::types::ParserContractSamples;
use std::hint;

/// Minimal parser fixture used to exercise zero-allocation empty-sample rejection.
struct NoopParser;

/// Minimal session fixture paired with [`NoopParser`].
struct NoopSession;

impl<'a> From<(&'a NoopParser, &'a mut ())> for NoopSession {
    fn from(_: (&'a NoopParser, &'a mut ())) -> Self {
        Self
    }
}

impl ParserSessionServicePort<(), (), ()> for NoopSession {
    fn parse<'a>(
        &'a mut self,
        _source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, (), (), ()>, ParseError> {
        Err(ParseError::EmptyTree)
    }

    fn retained_capacity(&self) -> BufferCapacity {
        BufferCapacity::from(0_usize)
    }

    fn reset_storage(&mut self) {}
}

impl ParserServicePort for NoopParser {
    type Kind = ();
    type Field = ();
    type Storage = ();
    type Extra = ();
    type Session<'a> = NoopSession;

    fn storage(&self) {}
}

/// Verify empty-sample contract rejection allocates zero heap blocks.
fn measure_empty_contract_rejection() {
    let service = ryo_parser::factory::new(Off, NoopParser);
    let samples = ParserContractSamples {
        valid_samples: &[],
        malformed_samples: &[],
        deep_valid_250: ParserSource::from(""),
        deep_valid_1000: ParserSource::from(""),
        deep_unclosed_250: ParserSource::from(""),
        deep_unclosed_1000: ParserSource::from(""),
        huge_valid_sample: ParserSource::from(""),
        small_valid_sample: ParserSource::from(""),
        max_retained_capacity: BufferCapacity::from(0_usize),
    };
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    let verdict = hint::black_box(service.check_parser_invariants(&samples));
    let live = HeapStats::get();
    assert_eq!(verdict, Err(ContractError::EmptyValidSamples));
    let after = HeapStats::get();
    drop(profiler);
    assert_eq!(
        live.total_blocks.saturating_sub(before.total_blocks),
        0_u64,
        "empty sample contract rejection must allocate zero heap blocks"
    );
    assert_eq!(
        after.curr_bytes, before.curr_bytes,
        "empty sample contract rejection must retain zero live heap bytes"
    );
    ryo_replay::emit_allocation_sample(
        "verification/empty_contract_rejection",
        after.max_bytes.saturating_sub(before.curr_bytes),
        live.total_blocks.saturating_sub(before.total_blocks),
        live.total_bytes.saturating_sub(before.total_bytes),
    );
}

ryo_replay::allocation_cases! {
    fn empty_contract_rejection_allocates_zero_blocks() {
        measure_empty_contract_rejection();
    }
}
