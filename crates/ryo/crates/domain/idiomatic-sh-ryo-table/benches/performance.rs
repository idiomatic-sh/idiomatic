//! Measure each public table value against two input sizes.
use ryo_table::row_key::service as row_key;
use ryo_table::row_lookup::service as row_lookup;
use ryo_table::table::schema as table_schema;
use ryo_table::table::service as table;

mod report;

use divan::Bencher;
use rustc_hash::FxHasher;
use ryo_table::{
    CellKind, CellWord, Half, IndexKey, IndexSpare, NameText, RowCount, Shape, ShapeColumn,
    WordMap, WordRenumbering,
};
use std::borrow::Borrow as _;
use std::hash::{Hash as _, Hasher as _};
use std::hint::black_box;
use std::io::{self, Write as _};
use std::process::{Command, Stdio};

/// Number of columns, words or rows in the smaller input.
const SIZE: u32 = 256;

/// Construct a schema with a distinct owned name for every column.
fn columns(count: u32) -> Vec<ShapeColumn> {
    (0..count)
        .map(|ordinal| ShapeColumn {
            name: ordinal.to_string().into(),
            kind: CellKind::Number,
        })
        .collect()
}

/// Logical cell containing one ordinal.
fn word(ordinal: u32) -> CellWord {
    u64::from(ordinal).into()
}

/// A fresh mapping for a file without reserved names.
fn empty_map() -> WordMap {
    table::word_map(WordRenumbering(&[]), table::reserved_words(word(u32::MAX)))
}

/// Transfer the prepared column list into the shared shape.
#[divan::bench(name = "shape/from", args = [SIZE, 4 * SIZE])]
fn shape_from(bencher: Bencher<'_, '_>, count: u32) {
    bencher
        .with_inputs(|| columns(count))
        .bench_local_values(Shape::from);
}

/// Read the columns and find the last name in a schema of this width.
#[divan::bench(name = "shape/columns", args = [SIZE, 4 * SIZE])]
fn shape_columns(bencher: Bencher<'_, '_>, count: u32) {
    let shape = Shape::from(columns(count));
    let last = (count - 1).to_string();
    bencher.bench_local(|| {
        let _observed = black_box(table_schema::columns(&shape));
        black_box(table_schema::column_number(
            &shape,
            NameText::from(black_box(last.as_str())),
        ))
    });
}

/// Share a prepared schema once per consumer.
#[divan::bench(name = "shape/clone", args = [SIZE, 4 * SIZE])]
fn shape_clone(bencher: Bencher<'_, '_>, count: u32) {
    let shape = Shape::from(columns(count));
    bencher.bench_local(|| {
        for _ in 0..count {
            let _observed = black_box(shape.clone());
        }
    });
}

/// Reserve a mapping for each word and snapshot its prefix.
#[divan::bench(name = "word_map/new", args = [SIZE, 4 * SIZE])]
fn word_map_new(bencher: Bencher<'_, '_>, count: u32) {
    let prefix: Vec<Half> = (0..count).map(Half::from).collect();
    bencher.bench_local(|| {
        let mut reserved = table::reserved_words(word(u32::MAX));
        for ordinal in 0..count {
            table::reserve(&mut reserved, word(ordinal), word(ordinal + count));
        }
        table::word_map(WordRenumbering(&prefix), reserved)
    });
}

/// Add a contiguous file-owned suffix.
#[divan::bench(name = "word_map/own", args = [SIZE, 4 * SIZE])]
fn word_map_own(bencher: Bencher<'_, '_>, count: u32) {
    bencher.with_inputs(empty_map).bench_local_refs(|map| {
        for ordinal in 0..count {
            table::own(map, word(ordinal), word(ordinal + count));
        }
        let _observed = black_box(map);
    });
}

/// Translate each file id with its already prepared map.
#[divan::bench(name = "word_map/run_word", args = [SIZE, 4 * SIZE])]
fn word_map_run_word(bencher: Bencher<'_, '_>, count: u32) {
    let prefix: Vec<Half> = (0..count).rev().map(Half::from).collect();
    let map = table::word_map(
        WordRenumbering(&prefix),
        table::reserved_words(word(u32::MAX)),
    );
    bencher.bench_local(|| {
        for ordinal in 0..count {
            let _observed = black_box(table::run_word(&map, black_box(word(ordinal))));
        }
    });
}

/// Build from a row callback and from a prepared batch of keys in the holder's spare.
#[divan::bench(name = "column_index/build", args = [SIZE, 4 * SIZE])]
fn column_index_build(bencher: Bencher<'_, '_>, count: u32) {
    let mut spare = IndexSpare::default();
    let rows = RowCount::from((0..count).len());
    bencher.bench_local(|| {
        let index = row_lookup::build(rows, |row| u64::from(u32::from(row)).into(), &mut spare);
        row_lookup::give_back(black_box(index), &mut spare);
        let mut keys = row_lookup::take_keys(&mut spare);
        keys.extend(
            (0..count)
                .map(|ordinal| row_lookup::key_of([word(ordinal), word(ordinal + 1)].into_iter())),
        );
        let batched = row_lookup::from_keys(rows, keys, &mut spare);
        row_lookup::give_back(black_box(batched), &mut spare);
    });
}

/// Borrow the matching rows for every key and return the index buffers.
#[divan::bench(name = "column_index/get", args = [SIZE, 4 * SIZE])]
fn column_index_get(bencher: Bencher<'_, '_>, count: u32) {
    bencher
        .with_inputs(|| {
            let mut spare = IndexSpare::default();
            let index = row_lookup::build(
                RowCount::from((0..count).len()),
                |row| u64::from(u32::from(row)).into(),
                &mut spare,
            );
            (index, spare)
        })
        .bench_local_values(|(index, mut spare)| {
            for ordinal in 0..count {
                let _observed =
                    black_box(row_lookup::get(&index, IndexKey::from(u64::from(ordinal))));
            }
            row_lookup::give_back(index, &mut spare);
        });
}

/// Make, borrow, compare and hash a key for each row.
#[divan::bench(name = "inline_key/of", args = [SIZE, 4 * SIZE])]
fn inline_key_of(bencher: Bencher<'_, '_>, count: u32) {
    let rows: Vec<_> = (0..count)
        .map(|ordinal| [word(ordinal), word(ordinal + 1)])
        .collect();
    let reference = row_key::from_cells(&[word(0), word(1)]);
    bencher.bench_local(|| {
        let mut hash = FxHasher::default();
        for row in &rows {
            let key = row_key::from_cells(black_box(row));
            let _: &[CellWord] = black_box(key.borrow());
            let _observed = black_box(key == reference);
            key.hash(&mut hash);
        }
        hash.finish()
    });
}

/// Captures the standard Divan report without putting a second clock around the measured work.
fn measure(samples: u32) -> io::Result<()> {
    let child = Command::new(std::env::current_exe()?)
        .arg("--divan-samples")
        .arg(samples.to_string())
        .stderr(Stdio::inherit())
        .output()?;
    let mut output = io::stdout().lock();
    output.write_all(&child.stdout)?;
    if !child.status.success() {
        return Err(io::Error::other(child.status.to_string()));
    }
    let table = str::from_utf8(&child.stdout).map_err(io::Error::other)?;
    report::write(table, SIZE, &mut output)
}

/// Run the paired report by default and leave Divan’s other options available.
fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args()
        .skip(1)
        .filter(|arg| arg != "--bench")
        .collect();
    match args.as_slice() {
        [flag, count] if flag == "--divan-samples" => {
            let samples = count.parse::<u32>().map_err(io::Error::other)?;
            divan::Divan::default().sample_count(samples).run_benches();
        }
        [flag, count] if flag == "--sample-count" => {
            measure(count.parse::<u32>().map_err(io::Error::other)?)?;
        }
        [] => measure(3)?,
        _ => divan::main(),
    }
    Ok(())
}
