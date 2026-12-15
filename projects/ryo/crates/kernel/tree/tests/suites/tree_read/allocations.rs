use crate::builder::{read, token_file};
use ryo_tree::{FileTree, FileTrees as _, TreeRead as _, TreeWrite as _};

#[test]
fn tree_reads_cross_no_owned_cell() {
    if !crate::isolated(concat!(module_path!(), "::tree_reads_cross_no_owned_cell")) {
        return;
    }
    let _prof = dhat::Profiler::builder().testing().build();
    for n in [256, 1024] {
        let mut tree = crate::trees(instrumentation::Off).empty();
        token_file(&mut tree, n);
        let before = crate::blocks();
        let before_live = crate::live_bytes();
        read(&tree, n);
        assert_eq!(crate::blocks() - before, 0);
        assert_eq!(crate::live_bytes(), before_live);
    }
}

/// Number of distinct grammar kinds exercised in the CSR allocation scaling check.
const CSR_KINDS: u16 = 200;
/// Base element count `N` for the `N -> 4N` CSR allocation test.
const CSR_BASE_N: u32 = 2_500;
/// Scaled element count `4N` for the `N -> 4N` CSR allocation test.
const CSR_FOUR_N: u32 = 4 * CSR_BASE_N;

/// Write a single-root file with `elements` nodes and tokens spread across `CSR_KINDS` kinds,
/// stopping right before `finished` builds the per-kind CSR.
fn write_multi_kind_body<I, L>(
    tree: &mut FileTree<I, L>,
    elements: u32,
) -> ryo_tree::FileTreeWriter<'_, I, L>
where
    I: instrumentation::Instruments,
    L: ryo_table::row_lookup::interface::RowLookupServicePort,
{
    let mut sink = tree.writer(usize::from(CSR_KINDS).into());
    sink.enter_node(0_u16.into(), 0_u16.into(), 0_u32.into());
    for index in 1_u32..elements {
        let kind = u16::try_from(index % u32::from(CSR_KINDS)).unwrap();
        sink.token(
            kind.into(),
            0_u16.into(),
            (index - 1_u32).into(),
            index.into(),
        );
    }
    sink.leave_node((elements - 1_u32).into());
    sink
}

/// Measure cold CSR build allocations, live bytes, and zero-allocation lookups for `elements`.
fn measure_cold_csr(
    elements: u32,
) -> (
    FileTree<instrumentation::Off, impl ryo_table::row_lookup::interface::RowLookupServicePort>,
    u64,
    usize,
) {
    let mut tree = crate::trees(instrumentation::Off).empty();
    let mut sink = write_multi_kind_body(&mut tree, elements);

    let before_blocks = crate::blocks();
    let before_live = crate::live_bytes();
    let finished_tree = sink.finished();
    let csr_blocks = crate::blocks() - before_blocks;
    let csr_bytes = crate::live_bytes() - before_live;

    let read_blocks_before = crate::blocks();
    let read_live_before = crate::live_bytes();
    let mut seen = 0_usize;
    for kind in (0_u16..=CSR_KINDS + 4_u16).chain([u16::MAX]) {
        seen += finished_tree.ids_of_kind(kind.into()).len();
    }
    assert_eq!(
        seen,
        usize::try_from(elements).unwrap(),
        "CSR buckets must cover every written element"
    );
    assert_eq!(
        crate::blocks() - read_blocks_before,
        0_u64,
        "ids_of_kind reads must not allocate"
    );
    assert_eq!(
        crate::live_bytes(),
        read_live_before,
        "ids_of_kind reads must not retain heap bytes"
    );

    (tree, csr_blocks, csr_bytes)
}

#[test]
fn kind_csr_build_scales_linearly_with_constant_blocks() {
    if !crate::isolated(concat!(
        module_path!(),
        "::kind_csr_build_scales_linearly_with_constant_blocks"
    )) {
        return;
    }
    let _prof = dhat::Profiler::builder().testing().build();

    let (_small_tree, small_blocks, small_bytes) = measure_cold_csr(CSR_BASE_N);
    let (mut large_tree, large_blocks, large_bytes) = measure_cold_csr(CSR_FOUR_N);

    assert!(
        small_blocks <= 4_u64 && large_blocks <= 4_u64,
        "CSR build must allocate <= 4 heap blocks across {CSR_KINDS} kinds: N={small_blocks}, 4N={large_blocks}"
    );
    assert_eq!(
        small_blocks, large_blocks,
        "CSR build block count must stay constant from N to 4N"
    );
    let max_compact = 4_usize * usize::try_from(CSR_FOUR_N).unwrap()
        + 4_usize * (usize::from(CSR_KINDS) + 2_usize)
        + 64_usize;
    assert!(
        large_bytes <= max_compact,
        "CSR live bytes at 4N={CSR_FOUR_N} ({large_bytes}) exceeded compact bound ({max_compact})"
    );
    assert_eq!(
        large_bytes - small_bytes,
        4_usize * usize::try_from(CSR_FOUR_N - CSR_BASE_N).unwrap(),
        "CSR memory must scale at exactly 4 bytes per additional element: small={small_bytes}, large={large_bytes}"
    );

    // Reusing the warmed FileTree for a second file must perform zero CSR allocations.
    let mut sink = write_multi_kind_body(&mut large_tree, CSR_BASE_N);
    let reuse_blocks_before = crate::blocks();
    let reuse_live_before = crate::live_bytes();
    let reused = sink.finished();
    assert_eq!(
        crate::blocks() - reuse_blocks_before,
        0_u64,
        "reused FileTree CSR build must allocate 0 blocks"
    );
    assert_eq!(
        crate::live_bytes(),
        reuse_live_before,
        "reused FileTree CSR build must retain 0 extra bytes"
    );
    assert_eq!(
        usize::from(reused.element_count()),
        usize::try_from(CSR_BASE_N).unwrap()
    );
}

use ryo_tree::tree_write::interface::{TreePublication as _, TreeWriteServicePort as _};
