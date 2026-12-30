//! Verify zero heap allocations for description capability queries.
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_relations::description::interface::DescriptionServicePort as _;
use ryo_relations::description::types::{
    FieldCode, FieldMultiplicity, MultiValuedFields, PropertySupport, SyntaxProperty,
    SyntaxPropertyMask,
};
use std::hint;
use std::io::{self, Write as _};

/// Measure zero-allocation capability and multiplicity queries.
fn measure_description() {
    let service = ryo_relations::factory::new(Off);
    let mask = SyntaxPropertyMask::EMPTY | SyntaxProperty::StaticName;
    let fields = MultiValuedFields::EMPTY | FieldCode::from(3_u16);
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let support = hint::black_box(
            service.property_support(hint::black_box(mask), SyntaxProperty::StaticName),
        );
        let mult = hint::black_box(
            service.field_multiplicity(hint::black_box(fields), FieldCode::from(3_u16)),
        );
        assert_eq!(support, PropertySupport::Supported);
        assert_eq!(mult, FieldMultiplicity::Multiple);
    }
    let after = HeapStats::get();
    drop(profiler);
    let total_blocks = after.total_blocks.saturating_sub(before.total_blocks);
    let max_bytes = after.max_bytes.saturating_sub(before.curr_bytes);
    assert_eq!(total_blocks, 0);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    drop(writeln!(
        io::stdout(),
        "RYO_DHAT_BMF\tdescription\tmax-bytes={max_bytes}\ttotal-blocks={total_blocks}"
    ));
}

ryo_replay::allocation_cases! {
    fn capability_queries_allocate_zero_blocks() {
        measure_description();
    }
}
