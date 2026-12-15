//! Verify capture path wrapping, native byte borrowing, and bijective 1-column distinct hashing.
use super::service::{ODD_K_64, first};
use super::types::CapturePath;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort as _;
use crate::run::concepts::row_groups::schema::{DistinctRows, Occurrence};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::types::{CellWord, DirectSlice, RowNumber};
use std::path::Path;
use std::ptr;
use std::sync::Arc;

#[derive(Clone, Copy)]
struct SliceColumn<'a>(&'a [CellWord]);

impl ColumnRead for SliceColumn<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        self.0
            .get(usize::try_from(u32::from(row)).unwrap_or(usize::MAX))
            .copied()
            .unwrap_or_else(|| u64::MAX.into())
    }

    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Contiguous(self.0)
    }
}

#[test]
fn preserves_native_capture_path_bytes() {
    let supplied: Arc<Path> = Arc::from(Path::new("dir/file"));
    let handle = Arc::downgrade(&supplied);
    let path = CapturePath::from(supplied);
    assert_eq!(handle.strong_count(), 1);
    let retained = handle
        .upgrade()
        .expect("capture retains the supplied allocation");
    let actual = <&[u8]>::from(TextBytes::from(&path));
    assert_eq!(actual, b"dir/file");
    assert!(ptr::eq(actual, retained.as_os_str().as_encoded_bytes()));
    drop(path);
    assert_eq!(handle.strong_count(), 1);
    drop(retained);
    assert_eq!(handle.strong_count(), 0);
}

#[test]
fn single_column_distinct_bijection_distinguishes_upper_32_bits() {
    assert_eq!(ODD_K_64 & 1, 1, "bijective multiplier must be odd");
    let words = [
        CellWord::from(0x0000_0001_0000_0042_u64),
        CellWord::from(0x0000_0002_0000_0042_u64),
        CellWord::from(0x0000_0001_0000_0042_u64),
    ];
    let col = SliceColumn(&words);
    let mut keys = DistinctRows::default();
    assert!(first(&mut keys, &[col], RowNumber::from(0)) == Occurrence::First);
    assert!(
        first(&mut keys, &[col], RowNumber::from(1)) == Occurrence::First,
        "distinct upper 32 bits must never collide in 1-col DistinctRows"
    );
    assert!(first(&mut keys, &[col], RowNumber::from(2)) == Occurrence::Repeated);
    let mut out = Vec::new();
    let kit = Recorder::default();
    let kernels = crate::test_kernels::worker(ryo_symbols::factory::new(Off), kit.clone());
    kernels.first_rows(
        &mut keys,
        &[col],
        [0_u32, 1, 2].into_iter().map(RowNumber::from),
        &mut out,
    );
    assert_eq!(out, vec![RowNumber::from(0), RowNumber::from(1)]);
    let snapshot = kit.snapshot().expect("duplicate removal closed");
    let measured = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::resources::service::first_rows"];
    assert_eq!(measured.calls, 1);
    assert_eq!(measured.counts["rows_out"], 2);
    kernels.first_rows(&mut keys, &[col], std::iter::empty(), &mut out);
    assert_eq!(out, Vec::<RowNumber>::new());
    let empty_snapshot = kit.snapshot().expect("empty input closed");
    let empty_measurement = &empty_snapshot.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::resources::service::first_rows"];
    assert_eq!(empty_measurement.calls, 2);
    assert_eq!(empty_measurement.counts["rows_out"], 2);
}
