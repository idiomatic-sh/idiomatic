//! engine's corpus workload.
use crate::graph;
use core::fmt::Display;
use core::str::{FromStr, Split};
use instrumentation::Off;
use ryo_language::FieldCode;
use ryo_language::KindBits;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort as IdentifierTest;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::Relation;
use ryo_replay::{Capture, Counterexample, OperationId, OracleChecks, ReplayError};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{ColumnName, ShapeColumn};
use ryo_tree::tree_read::types::{DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, TreeImpact};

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
fn next_int<T>(parts: &mut Split<'_, char>) -> Result<T, ReplayError>
where
    T: FromStr,
    T::Err: Display,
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
pub(crate) fn write_file_tree(writer: &mut impl TreeRead, events: &[TreeEvent]) {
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
            0 => writer.enter_node(kb, FieldCode::NO_FIELD, st),
            1 => writer.token(kb, FieldCode::NO_FIELD, st, en),
            2 => writer.decoded_token(
                kb,
                FieldCode::NO_FIELD,
                st,
                en,
                NameText::from(text.as_str()),
            ),
            3 => writer.leave_node(en),
            _ => writer.diagnose_with_metadata(st, en, NameText::from(text.as_str()), meta),
        }
    }
}

/// Builds the catalog [`Shape`] of a built-in relation.
pub(crate) fn relation_shape(rel: Relation) -> Shape {
    let catalog = graph::relations(Off);
    let cols: Vec<_> = catalog
        .columns(rel)
        .iter()
        .map(|&col| ShapeColumn {
            name: ColumnName::from(<&str>::from(catalog.column_name(col)).to_owned()),
            kind: catalog.kind(col),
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

/// Captured totals and the file identity of each scan or join projection.
#[derive(Eq, PartialEq)]
pub(crate) struct ProjectionAnswers<T, const N: usize> {
    /// Aggregate counts checked separately from the projected values.
    pub(crate) counts: [u64; N],
    /// File paths with the values expected from each file.
    pub(crate) rows: Vec<(String, T)>,
}

impl<Owner: ?Sized, T, const N: usize> Counterexample<Owner> for ProjectionAnswers<T, N> {
    fn change(&mut self) -> Result<(), ReplayError> {
        // Change a path without touching its cells, the row count or any totals.
        Counterexample::<Owner>::change(&mut self.rows)
    }
}

/// Each file has an all-token projection, a literal filter, and a carried rule.
pub(crate) type PublishedRows = [Vec<[u64; 5]>; 3];

/// Derive the two local projections directly from the capture, independently of
/// the language walker, screen proofs, evaluator and table codecs.
pub(crate) fn expected_rows(
    file: &FixtureFile,
    ordinal: usize,
    literal: &[u8],
) -> Result<PublishedRows, ReplayError> {
    let ordinal = u32::try_from(ordinal).map_err(|err| ReplayError::new(err.to_string()))?;
    let file_id = u64::from(ordinal);
    let mut rows = [Vec::new(), Vec::new(), Vec::new()];
    // Tree positions assign all nodes first, then tokens in capture order.
    let mut position = u64::try_from(file.events.iter().filter(|event| event.0 == 0).count())
        .map_err(|err| ReplayError::new(err.to_string()))?;
    let offset =
        |value: u32| usize::try_from(value).map_err(|err| ReplayError::new(err.to_string()));
    for event in &file.events {
        if matches!(event.0, 1 | 2) {
            let (start, end) = (event.2, event.3);
            let text = file
                .source
                .get(offset(start)?..offset(end)?)
                .ok_or_else(|| ReplayError::new("token outside source"))?;
            let prefix = file
                .source
                .get(..offset(start)?)
                .ok_or_else(|| ReplayError::new("token outside source"))?;
            let prefix = String::from_utf8_lossy(prefix);
            let mut lines = prefix.split('\n');
            let column = lines.next_back().map_or(0, |tail| tail.chars().count()) + 1;
            let line = lines.count() + 1;
            let row = [
                (file_id << u32::BITS) | position,
                file_id,
                (u64::from(start) << u32::BITS) | u64::from(end),
                u64::try_from(line).map_err(|err| ReplayError::new(err.to_string()))?,
                u64::try_from(column).map_err(|err| ReplayError::new(err.to_string()))?,
            ];
            rows[0].push(row);
            if text == literal {
                rows[1].push(row);
            }

            position += 1;
        }
    }
    Ok(rows)
}

/// Branch selected from the original capture before running the production service.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Branch {
    /// Whole file with a literal match.
    Match,
    /// Whole file with no literal match.
    Miss,
    /// Diagnostic forces both direct screen bindings to run.
    Recovered,
}

/// Rebase one original file to ordinal zero, preserving its syntax, bytes and links.
pub(crate) fn select_file(
    capture: &Capture,
    branch: Branch,
) -> Result<(String, FixtureFile), ReplayError> {
    let fixture = decode_capture(capture)?;
    for file in fixture.files {
        let rows = expected_rows(&file, 0, fixture.present_word.as_bytes())?;
        let actual = if file.events.iter().any(|event| event.0 == 4) {
            Branch::Recovered
        } else if rows[1].is_empty() {
            Branch::Miss
        } else {
            Branch::Match
        };
        if actual == branch && !rows[0].is_empty() {
            return Ok((fixture.present_word, file));
        }
    }
    Err(ReplayError::new("capture lacks the selected file branch"))
}

/// Identifier classifier accepting every non-empty word for word-clause screening.
pub(crate) struct AllIdentifiers;
impl IdentifierTest for AllIdentifiers {
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (text, slot) in texts.iter().zip(out.iter_mut()) {
            *slot = if <&str>::from(*text).is_empty() {
                WordForm::NotIdentifier
            } else {
                WordForm::Identifier
            };
        }
    }
}

/// Static identifier classifier reference for screen preparation.
pub(crate) static ALL_IDENTIFIERS: AllIdentifiers = AllIdentifiers;
