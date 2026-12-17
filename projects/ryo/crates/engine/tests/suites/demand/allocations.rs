//! Steady-state demand memory checks.
use crate::scan_measure::{self, Paths};
#[test]
fn selected_demand_reuses_its_column_storage() {
    if !crate::isolated(concat!(
        module_path!(),
        "::selected_demand_reuses_its_column_storage"
    )) {
        return;
    }
    let _profiler = crate::profile("demand/storage");
    let src = scan_measure::build_source_with_rows(16);
    let selections: Vec<_> = (0_u32..32).map(|n| (src.as_slice(), n)).collect();
    let misses = scan_measure::measure(Paths::Same, &selections);
    let hits = scan_measure::measure(Paths::Same, &[(src.as_slice(), 0); 32]);
    assert!(
        misses[31].live > hits[31].live,
        "distinct selections must have independent entries"
    );
    assert_eq!(
        hits[3].live, hits[31].live,
        "one repeated selection should not accumulate cached demands"
    );
    assert!(
        misses.iter().map(|sample| sample.blocks).sum::<u64>()
            > hits.iter().map(|sample| sample.blocks).sum::<u64>(),
        "cache hits avoid rebuilding each demand"
    );

    let interleaved: Vec<_> = (0_u32..32).map(|idx| (src.as_slice(), idx % 2)).collect();
    let two = scan_measure::measure(Paths::Same, &interleaved);
    for (cached, repeated) in two.iter().zip(&hits).skip(4) {
        assert_eq!(
            cached.blocks, repeated.blocks,
            "interleaving two cached selections must not rebuild columns"
        );
    }
}
