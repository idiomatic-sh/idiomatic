//! engine's corpus workload.

use ryo_language::{FileTreeWriter, KindBits, NO_FIELD, NameText, Offset, TreeWrite as _};
use ryo_relations::{Catalog as _, CatalogService, Relation};
use ryo_replay::{Capture, OperationId, OracleChecks, ReplayError};
use ryo_table::{ColumnName, Shape, ShapeColumn};
use ryo_tree::{DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, TreeImpact};

/// One preorder tree event `(tag, kind, start, end, text)` decoded from `RYOENG01`.
#[derive(Clone, Debug)]
pub(crate) struct TreeEvent(pub u8, pub u16, pub u32, pub u32, pub String);

/// One corpus-derived file payload inside an [`EngineFixture`].
#[derive(Clone, Debug)]
pub(crate) struct FixtureFile {
    /// Repository-relative file path.
    pub path: String,
    /// Raw UTF-8 source bytes sliced from the corpus.
    pub source: Vec<u8>,
    /// Preorder syntax events derived from the corpus tree.
    pub events: Vec<TreeEvent>,
    /// Token-link `(source_position, target_position)` pairs.
    pub links: Vec<(u32, u32)>,
}

/// Complete multi-file corpus fixture decoded from `capture.bin`.
#[derive(Clone, Debug)]
pub(crate) struct EngineFixture {
    /// Present identifier word chosen from a subset of corpus files.
    pub present_word: String,
    /// Multi-file corpus batch.
    pub files: Vec<FixtureFile>,
    /// Non-refused `(workspace_file, member_file)` pairs from corpus manifests.
    pub memberships: Vec<(u32, u32)>,
    /// Pinned oracle totals `(screen[5], scan[7], cross_file[4])`.
    pub expected: [u64; 16],
}

/// Parses one lowercase hex string into raw bytes.
fn decode_hex(hex: &str) -> Result<Vec<u8>, ReplayError> {
    let bytes = hex.as_bytes();
    let (chunks, rem) = bytes.as_chunks::<2>();
    if !rem.is_empty() {
        return Err(ReplayError::new("odd hex length"));
    }
    let mut out = Vec::with_capacity(chunks.len());
    for pair in chunks {
        let pair_str =
            core::str::from_utf8(pair).map_err(|err| ReplayError::new(err.to_string()))?;
        out.push(
            u8::from_str_radix(pair_str, 16).map_err(|err| ReplayError::new(err.to_string()))?,
        );
    }
    Ok(out)
}

/// Parses one integer field from `parts`.
fn next_int<T>(parts: &mut core::str::Split<'_, char>) -> Result<T, ReplayError>
where
    T: core::str::FromStr,
    T::Err: core::fmt::Display,
{
    parts
        .next()
        .ok_or_else(|| ReplayError::new("missing capture field"))?
        .parse::<T>()
        .map_err(|err| ReplayError::new(err.to_string()))
}

/// Decodes the verified `RYOENG01` UTF-8 line-framed payload from `capture`.
pub(crate) fn decode_capture(capture: &Capture) -> Result<EngineFixture, ReplayError> {
    let text = core::str::from_utf8(capture.file("capture.bin")?)
        .map_err(|err| ReplayError::new(err.to_string()))?;
    let mut lines = text.lines();
    if lines.next() != Some("RYOENG01") {
        return Err(ReplayError::new("capture missing RYOENG01 header"));
    }
    let (mut present_word, mut expected) = (String::from("item"), [0_u64; 16]);
    let (mut files, mut memberships): (Vec<FixtureFile>, Vec<(u32, u32)>) =
        (Vec::new(), Vec::new());
    for line in lines {
        let mut parts = line.split('\t');
        match parts.next() {
            Some("P") => parts.next().unwrap_or("item").clone_into(&mut present_word),
            Some("E") => {
                for slot in &mut expected {
                    *slot = next_int(&mut parts)?;
                }
            }
            Some("M") => memberships.push((next_int(&mut parts)?, next_int(&mut parts)?)),
            Some("F") => {
                let path = parts
                    .next()
                    .ok_or_else(|| ReplayError::new("missing path"))?
                    .to_owned();
                let source = decode_hex(parts.next().unwrap_or(""))?;
                files.push(FixtureFile {
                    path,
                    source,
                    events: Vec::new(),
                    links: Vec::new(),
                });
            }
            Some("T") => {
                if let Some(file) = files.last_mut() {
                    let ev = TreeEvent(
                        next_int(&mut parts)?,
                        next_int(&mut parts)?,
                        next_int(&mut parts)?,
                        next_int(&mut parts)?,
                        parts.next().unwrap_or("").to_owned(),
                    );
                    file.events.push(ev);
                }
            }
            Some("L") => {
                if let Some(file) = files.last_mut() {
                    file.links
                        .push((next_int(&mut parts)?, next_int(&mut parts)?));
                }
            }
            _ => {}
        }
    }
    Ok(EngineFixture {
        present_word,
        files,
        memberships,
        expected,
    })
}

/// Checks that the manifest operation count matches the decoded workload count.
pub(crate) fn check_ops(
    capture: &Capture,
    op: OperationId,
    actual: usize,
) -> Result<(), ReplayError> {
    let want = capture.operation_count(op)?;
    let got = u64::try_from(actual).map_err(|err| ReplayError::new(err.to_string()))?;
    (want == got)
        .then_some(())
        .ok_or_else(|| ReplayError::new(format!("expected {want}, got {got}")))
}

/// Records exact `u64` oracle checks into `checks`.
pub(crate) fn check_all(checks: &mut OracleChecks, names: &[&str], exp: &[u64], act: &[u64]) {
    for ((&name, &want), &got) in names.iter().zip(exp).zip(act) {
        let verdict = (got == want)
            .then_some(())
            .ok_or_else(|| ReplayError::new(format!("{name}: expected {want}, got {got}")));
        checks.check(name, verdict);
    }
}

/// Writes one corpus file's preorder events into `writer`.
pub(crate) fn write_file_tree(writer: &mut FileTreeWriter<'_>, events: &[TreeEvent]) {
    let meta = DiagnosticMetadata {
        phase: DiagnosticPhase::Parse,
        impact: TreeImpact::Incomplete,
        code: DiagnosticCode::from("P001"),
    };
    for TreeEvent(tag, kind, start, end, text) in events {
        let (kb, st, en) = (
            KindBits::from(*kind),
            Offset::from(*start),
            Offset::from(*end),
        );
        match *tag {
            0 => writer.enter_node(kb, NO_FIELD, st),
            1 => writer.token(kb, NO_FIELD, st, en),
            2 => writer.decoded_token(kb, NO_FIELD, st, en, NameText::from(text.as_str())),
            3 => writer.leave_node(en),
            _ => writer.diagnose_with_metadata(st, en, NameText::from(text.as_str()), meta),
        }
    }
}

/// Builds the catalog [`Shape`] of a built-in relation.
pub(crate) fn relation_shape(rel: Relation) -> Shape {
    let cols: Vec<_> = CatalogService
        .columns(rel)
        .iter()
        .map(|&col| ShapeColumn {
            name: ColumnName::from(<&str>::from(CatalogService.column_name(col)).to_owned()),
            kind: CatalogService.kind(col),
        })
        .collect();
    Shape::from(cols)
}

/// Builds a synthetic corpus-shaped [`FixtureFile`] for Divan growth workloads.
pub(crate) fn synthetic_file(idx: u32, present_word: &str) -> FixtureFile {
    let body = if idx.is_multiple_of(2) {
        format!("{present_word} alpha beta gamma")
    } else {
        "other alpha beta gamma".to_owned()
    };
    let word_end = u32::try_from(body.find(' ').unwrap_or(5)).unwrap_or(5);
    let total = u32::try_from(body.len()).unwrap_or(word_end);
    let ev = |tag, kind, start, end| TreeEvent(tag, kind, start, end, String::new());
    FixtureFile {
        path: format!("src/mod_{idx:04}.src"),
        source: body.into_bytes(),
        links: vec![(2, 3), (3, 4)],
        events: vec![
            ev(0, 0, 0, 0),
            ev(0, 1, 0, 0),
            ev(1, 2, 0, word_end),
            ev(1, 2, word_end.saturating_add(1), word_end.saturating_add(6)),
            ev(
                1,
                2,
                word_end.saturating_add(7),
                word_end.saturating_add(11),
            ),
            ev(3, 0, 0, total),
            ev(3, 0, 0, total),
        ],
    }
}
