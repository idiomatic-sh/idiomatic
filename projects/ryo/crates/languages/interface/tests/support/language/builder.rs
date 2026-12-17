//! Decoder for captured language requests and their independent count receipts.
use crate::author_fixture;
use instrumentation::Off;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as _;
use ryo_language::author::concepts::element_reads::types::Elements;
use ryo_language::author::concepts::keys::interface::KeysServicePort as Keys;
use ryo_language::author::concepts::keys::types::{
    KeyStep, KeyWordPush, RetainedKeyIndex, ShapeWord, StructuralKeySlot,
};
use ryo_language::author::concepts::shapes::interface::ShapesServicePort as _;
use ryo_language::author::concepts::shapes::types::{PreparedShapes, ShapeClass, ShapeIndex};
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::project::concepts::inputs::interface::ProjectInputsServicePort as _;
use ryo_replay::{Capture, OperationId, ReplayError};
use ryo_table::table::types::Position;
use ryo_tree::tree_read::types::FieldCode;
use ryo_tree::tree_read::types::Flags;
use std::array::TryFromSliceError;

/// Magic header guarding `RYOLNG01` multi-file language replay captures.
const MAGIC: &[u8; 8] = b"RYOLNG01";

/// One preorder tree builder event decoded from a corpus capture.
#[derive(Clone, Debug)]
pub(crate) enum FixtureEvent {
    /// Enter a non-leaf node of `kind` at `start`.
    EnterNode {
        /// Grammar node kind.
        kind: u16,
        /// Starting byte offset.
        start: u32,
    },
    /// Emit a raw source token of `kind` over `start..end`.
    Token {
        /// Grammar token kind.
        kind: u16,
        /// Starting byte offset.
        start: u32,
        /// Exclusive ending byte offset.
        end: u32,
    },
    /// Emit a token with parser-decoded text.
    DecodedToken {
        /// Grammar token kind.
        kind: u16,
        /// Starting byte offset.
        start: u32,
        /// Exclusive ending byte offset.
        end: u32,
        /// Parser-decoded UTF-8 text.
        decoded: String,
    },
    /// Attach a scalar property to the innermost open node.
    NodeProperty {
        /// Property vocabulary identifier.
        property: u16,
        /// Recorded scalar value.
        value: String,
    },
    /// Leave the innermost open node at `end`.
    LeaveNode {
        /// Exclusive ending byte offset.
        end: u32,
    },
    /// Record a syntax diagnostic over `start..end`.
    Diagnose {
        /// Starting byte offset.
        start: u32,
        /// Exclusive ending byte offset.
        end: u32,
        /// Diagnostic message text.
        message: String,
    },
}

/// One corpus-derived file payload inside a `LanguageFixture`.
#[derive(Clone, Debug)]
pub(crate) struct FixtureFile {
    /// Repository-relative file path.
    pub path: String,
    /// Raw UTF-8 source bytes sliced from the corpus.
    pub source: Vec<u8>,
    /// Preorder syntax events derived from the corpus tree.
    pub events: Vec<FixtureEvent>,
    /// Relative and external link targets for `TargetsService`.
    pub targets: Vec<String>,
    /// Written float decimals paired with IEEE-754 binary64 bit patterns.
    pub floats: Vec<(String, u64)>,
    /// Token-link `(source_position, target_position)` pairs.
    pub links: Vec<(u32, u32)>,
}

/// One repository manifest entry inside a `LanguageFixture`.
#[derive(Clone, Debug)]
pub(crate) struct FixtureManifest {
    /// Repository-relative manifest path.
    pub path: String,
    /// Workspace manifest file ordinal.
    pub workspace_file: u32,
    /// Member file ordinals belonging to this workspace.
    pub member_files: Vec<u32>,
    /// Package dependency spellings derived from the corpus vocabulary.
    pub dependencies: Vec<String>,
    /// Whether this manifest is refused during project resolution.
    pub refused: bool,
}

/// Expected oracle totals pinned in a `RYOLNG01` capture across all four suites.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExpectedCounts {
    /// Total elements constructed by `AuthorReplay`.
    pub(crate) author_elements: u64,
    /// Total interned symbols accumulated by `AuthorReplay`.
    pub(crate) author_symbols: u64,
    /// Total nodes assigned an expression shape class by `AuthorReplay`.
    pub(crate) author_shape_classes: u64,
    /// Total distinct structural keys interned by `AuthorReplay`.
    pub(crate) author_keys_distinct: u64,
    /// Total internal targets classified by `AuthorReplay`.
    pub(crate) author_inside_targets: u64,
    /// Total exact binary64 literals detected by `AuthorReplay`.
    pub(crate) author_exact_floats: u64,
    /// Total whole-relation `token-link` rows filled by `ConnectionReplay`.
    connection_filled_rows: u64,
    /// Total keyed `token-link` rows filled by `ConnectionReplay`.
    connection_keyed_rows: u64,
    /// Total named-relation rows filled by `ConnectionReplay`.
    connection_named_rows: u64,
    /// Total `syntax-error` rows emitted by `ConnectionReplay`.
    connection_syntax_errors: u64,
    /// Total rendered nodes produced by `ConnectionReplay`.
    connection_rendered: u64,
    /// Total files visited by `WalkReplay`.
    walk_files: u64,
    /// Total `FileTree` elements built by `WalkReplay`.
    walk_elements: u64,
    /// Total non-`NO_SYMBOL` token words interned by `WalkReplay`.
    walk_token_words: u64,
    /// Total `token-link` rows filled by `WalkReplay`.
    walk_filled_rows: u64,
    /// Total project and file candidate entries collected by `ProjectReplay`.
    project_entries: u64,
    /// Total `workspace-member` rows emitted by `ProjectReplay`.
    project_workspace_rows: u64,
    /// Total `package-dependency` rows emitted by `ProjectReplay`.
    project_dep_rows: u64,
    /// Total per-file project rows drained by `ProjectReplay`.
    project_file_rows: u64,
    /// Total refused manifests observed by `ProjectReplay`.
    project_refused: u64,
}

impl ExpectedCounts {
    /// Returns `(filled_rows, keyed_rows, named_rows, syntax_errors, rendered)` for `ConnectionReplay`.
    pub(crate) const fn connection(&self) -> (u64, u64, u64, u64, u64) {
        (
            self.connection_filled_rows,
            self.connection_keyed_rows,
            self.connection_named_rows,
            self.connection_syntax_errors,
            self.connection_rendered,
        )
    }

    /// Returns `(files, elements, token_words, filled_rows)` for `WalkReplay`.
    pub(crate) const fn walk(&self) -> (u64, u64, u64, u64) {
        (
            self.walk_files,
            self.walk_elements,
            self.walk_token_words,
            self.walk_filled_rows,
        )
    }

    /// Returns `(entries, workspace_rows, dep_rows, file_rows, refused)` for `ProjectReplay`.
    pub(crate) const fn project(&self) -> (u64, u64, u64, u64, u64) {
        (
            self.project_entries,
            self.project_workspace_rows,
            self.project_dep_rows,
            self.project_file_rows,
            self.project_refused,
        )
    }
}

/// Complete multi-file corpus fixture decoded from `capture.bin`.
#[derive(Clone, Debug)]
pub(crate) struct LanguageFixture {
    /// Number of grammar kinds in this corpus vocabulary.
    pub vocab_kinds: u16,
    /// Distinct fixed vocabulary spellings from the corpus.
    pub fixed_names: Vec<String>,
    /// Multi-file corpus batch.
    pub files: Vec<FixtureFile>,
    /// Repository manifest inventory.
    pub manifests: Vec<FixtureManifest>,
    /// Pinned oracle totals across all four replay suites.
    pub expected: ExpectedCounts,
}

/// Cursor over a verified `RYOLNG01` byte slice.
struct Reader<'a> {
    /// Remaining unread bytes.
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    /// Consumes exactly `len` bytes from the front of the cursor.
    fn take(&mut self, len: usize) -> Result<&'a [u8], ReplayError> {
        let Some((head, tail)) = self.bytes.split_at_checked(len) else {
            return Err(ReplayError::new("unexpected EOF in RYOLNG01 capture"));
        };
        self.bytes = tail;
        Ok(head)
    }

    /// Reads one unsigned byte.
    fn read_u8(&mut self) -> Result<u8, ReplayError> {
        let slice = self.take(1_usize)?;
        slice
            .first()
            .copied()
            .ok_or_else(|| ReplayError::new("missing u8 byte"))
    }

    /// Reads one little-endian `u16`.
    fn read_u16(&mut self) -> Result<u16, ReplayError> {
        let raw: [u8; 2] = self
            .take(2_usize)?
            .try_into()
            .map_err(|error: TryFromSliceError| ReplayError::new(format!("short u16: {error}")))?;
        Ok(u16::from_le_bytes(raw))
    }

    /// Reads one little-endian `u32`.
    fn read_u32(&mut self) -> Result<u32, ReplayError> {
        let raw: [u8; 4] = self
            .take(4_usize)?
            .try_into()
            .map_err(|error: TryFromSliceError| ReplayError::new(format!("short u32: {error}")))?;
        Ok(u32::from_le_bytes(raw))
    }

    /// Reads one little-endian `u64`.
    fn read_u64(&mut self) -> Result<u64, ReplayError> {
        let raw: [u8; 8] = self
            .take(8_usize)?
            .try_into()
            .map_err(|error: TryFromSliceError| ReplayError::new(format!("short u64: {error}")))?;
        Ok(u64::from_le_bytes(raw))
    }

    /// Reads one `u32`-length-prefixed byte vector.
    fn read_bytes(&mut self) -> Result<Vec<u8>, ReplayError> {
        let len = usize::try_from(self.read_u32()?)
            .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(self.take(len)?.to_vec())
    }

    /// Reads one `u32`-length-prefixed UTF-8 string.
    fn read_string(&mut self) -> Result<String, ReplayError> {
        let bytes = self.read_bytes()?;
        String::from_utf8(bytes)
            .map_err(|error| ReplayError::new(format!("non-UTF-8 string in capture: {error}")))
    }
}

/// Decodes one `FixtureEvent` from `reader`.
fn decode_event(reader: &mut Reader<'_>) -> Result<FixtureEvent, ReplayError> {
    let tag = reader.read_u8()?;
    match tag {
        0_u8 => Ok(FixtureEvent::EnterNode {
            kind: reader.read_u16()?,
            start: reader.read_u32()?,
        }),
        1_u8 => Ok(FixtureEvent::Token {
            kind: reader.read_u16()?,
            start: reader.read_u32()?,
            end: reader.read_u32()?,
        }),
        2_u8 => Ok(FixtureEvent::DecodedToken {
            kind: reader.read_u16()?,
            start: reader.read_u32()?,
            end: reader.read_u32()?,
            decoded: reader.read_string()?,
        }),
        3_u8 => Ok(FixtureEvent::NodeProperty {
            property: reader.read_u16()?,
            value: reader.read_string()?,
        }),
        4_u8 => Ok(FixtureEvent::LeaveNode {
            end: reader.read_u32()?,
        }),
        5_u8 => Ok(FixtureEvent::Diagnose {
            start: reader.read_u32()?,
            end: reader.read_u32()?,
            message: reader.read_string()?,
        }),
        other => Err(ReplayError::new(format!(
            "unknown event tag {other} in RYOLNG01 capture"
        ))),
    }
}

/// Decodes one `FixtureFile` from `reader`.
fn decode_file(reader: &mut Reader<'_>) -> Result<FixtureFile, ReplayError> {
    let path = reader.read_string()?;
    let source = reader.read_bytes()?;
    let event_count =
        usize::try_from(reader.read_u32()?).map_err(|error| ReplayError::new(error.to_string()))?;
    let mut events = Vec::with_capacity(event_count);
    for _ in 0_usize..event_count {
        events.push(decode_event(reader)?);
    }
    let target_count =
        usize::try_from(reader.read_u32()?).map_err(|error| ReplayError::new(error.to_string()))?;
    let mut targets = Vec::with_capacity(target_count);
    for _ in 0_usize..target_count {
        targets.push(reader.read_string()?);
    }
    let float_count =
        usize::try_from(reader.read_u32()?).map_err(|error| ReplayError::new(error.to_string()))?;
    let mut floats = Vec::with_capacity(float_count);
    for _ in 0_usize..float_count {
        let written = reader.read_string()?;
        let bits = reader.read_u64()?;
        floats.push((written, bits));
    }
    let link_count =
        usize::try_from(reader.read_u32()?).map_err(|error| ReplayError::new(error.to_string()))?;
    let mut links = Vec::with_capacity(link_count);
    for _ in 0_usize..link_count {
        let src = reader.read_u32()?;
        let dst = reader.read_u32()?;
        links.push((src, dst));
    }
    Ok(FixtureFile {
        path,
        source,
        events,
        targets,
        floats,
        links,
    })
}

/// Decodes one `FixtureManifest` from `reader`.
fn decode_manifest(reader: &mut Reader<'_>) -> Result<FixtureManifest, ReplayError> {
    let path = reader.read_string()?;
    let workspace_file = reader.read_u32()?;
    let member_count =
        usize::try_from(reader.read_u32()?).map_err(|error| ReplayError::new(error.to_string()))?;
    let mut member_files = Vec::with_capacity(member_count);
    for _ in 0_usize..member_count {
        member_files.push(reader.read_u32()?);
    }
    let dep_count =
        usize::try_from(reader.read_u32()?).map_err(|error| ReplayError::new(error.to_string()))?;
    let mut dependencies = Vec::with_capacity(dep_count);
    for _ in 0_usize..dep_count {
        dependencies.push(reader.read_string()?);
    }
    let refused = reader.read_u8()? != 0_u8;
    Ok(FixtureManifest {
        path,
        workspace_file,
        member_files,
        dependencies,
        refused,
    })
}

/// Decodes the verified `RYOLNG01` payload from `capture`.
pub(crate) fn decode_capture(capture: &Capture) -> Result<LanguageFixture, ReplayError> {
    let bytes = capture.file("capture.bin")?;
    let body = bytes
        .strip_prefix(MAGIC)
        .ok_or_else(|| ReplayError::new("capture payload missing RYOLNG01 magic"))?;
    let mut reader = Reader { bytes: body };
    let vocab_kinds = reader.read_u16()?;

    let fixed_count =
        usize::try_from(reader.read_u32()?).map_err(|error| ReplayError::new(error.to_string()))?;
    let mut fixed_names = Vec::with_capacity(fixed_count);
    for _ in 0_usize..fixed_count {
        fixed_names.push(reader.read_string()?);
    }

    let file_count =
        usize::try_from(reader.read_u32()?).map_err(|error| ReplayError::new(error.to_string()))?;
    let mut files = Vec::with_capacity(file_count);
    for _ in 0_usize..file_count {
        files.push(decode_file(&mut reader)?);
    }

    let manifest_count =
        usize::try_from(reader.read_u32()?).map_err(|error| ReplayError::new(error.to_string()))?;
    let mut manifests = Vec::with_capacity(manifest_count);
    for _ in 0_usize..manifest_count {
        manifests.push(decode_manifest(&mut reader)?);
    }

    let expected = ExpectedCounts {
        author_elements: reader.read_u64()?,
        author_symbols: reader.read_u64()?,
        author_shape_classes: reader.read_u64()?,
        author_keys_distinct: reader.read_u64()?,
        author_inside_targets: reader.read_u64()?,
        author_exact_floats: reader.read_u64()?,
        connection_filled_rows: reader.read_u64()?,
        connection_keyed_rows: reader.read_u64()?,
        connection_named_rows: reader.read_u64()?,
        connection_syntax_errors: reader.read_u64()?,
        connection_rendered: reader.read_u64()?,
        walk_files: reader.read_u64()?,
        walk_elements: reader.read_u64()?,
        walk_token_words: reader.read_u64()?,
        walk_filled_rows: reader.read_u64()?,
        project_entries: reader.read_u64()?,
        project_workspace_rows: reader.read_u64()?,
        project_dep_rows: reader.read_u64()?,
        project_file_rows: reader.read_u64()?,
        project_refused: reader.read_u64()?,
    };

    if !reader.bytes.is_empty() {
        return Err(ReplayError::new(format!(
            "trailing {} bytes in RYOLNG01 capture",
            reader.bytes.len()
        )));
    }

    Ok(LanguageFixture {
        vocab_kinds,
        fixed_names,
        files,
        manifests,
        expected,
    })
}

/// Checks that the declared manifest operation count matches the decoded workload count.
pub(crate) fn check_operation_count(
    capture: &Capture,
    operation: OperationId,
    actual: usize,
) -> Result<(), ReplayError> {
    let expected = capture.operation_count(operation)?;
    let observed = u64::try_from(actual).map_err(|error| ReplayError::new(error.to_string()))?;
    if expected != observed {
        return Err(ReplayError::new(format!(
            "operation expected {expected} calls, capture decoded {observed}"
        )));
    }
    Ok(())
}

/// Select the most eventful complete file and decode its independent shape representatives.
pub(crate) fn shape_input(
    capture: &Capture,
) -> Result<(FixtureFile, Vec<Option<u32>>), ReplayError> {
    let fixture = decode_capture(capture)?;
    let file = fixture
        .files
        .into_iter()
        .filter(|file| {
            !file
                .events
                .iter()
                .any(|event| matches!(event, FixtureEvent::Diagnose { .. }))
        })
        .max_by_key(|file| file.events.len())
        .ok_or_else(|| ReplayError::new("missing complete syntax tree"))?;
    let expected = str::from_utf8(capture.file("shape-classes.capture")?)
        .map_err(|error| ReplayError::new(error.to_string()))?
        .split_whitespace()
        .map(|slot| {
            if slot == "-" {
                Ok(None)
            } else {
                slot.parse::<u32>()
                    .map(Some)
                    .map_err(|error| ReplayError::new(error.to_string()))
            }
        })
        .collect::<Result<_, _>>()?;
    Ok((file, expected))
}

/// Observed totals from one `AuthorReplay` run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AuthorObserved {
    /// Total elements built across all corpus files.
    pub(crate) elements: u64,
    /// Total interned symbols across all corpus files.
    pub(crate) symbols: u64,
    /// Total nodes assigned an expression shape class.
    pub(crate) shape_classes: u64,
    /// Total distinct structural keys interned across files.
    pub(crate) keys_distinct: u64,
    /// Total internal link targets resolved.
    pub(crate) inside_targets: u64,
    /// Total exact binary64 float literals verified.
    pub(crate) exact_floats: u64,
    /// Non-empty flow vocabulary words checked.
    pub(crate) flow_words: u64,
}

impl AuthorObserved {
    /// Decode the independent receipt totals recorded for this source batch.
    pub(crate) fn expected(fixture: &LanguageFixture) -> Self {
        Self {
            elements: fixture.expected.author_elements,
            symbols: fixture.expected.author_symbols,
            shape_classes: fixture.expected.author_shape_classes,
            keys_distinct: fixture.expected.author_keys_distinct,
            inside_targets: fixture.expected.author_inside_targets,
            exact_floats: fixture.expected.author_exact_floats,
            flow_words: u64::try_from(fixture.files.len()).unwrap_or(u64::MAX),
        }
    }

    /// Pair each pinned total with the corresponding observed value.
    pub(crate) fn comparisons(&self, actual: Self) -> [(&'static str, u64, u64); 7] {
        [
            ("elements", self.elements, actual.elements),
            ("symbols", self.symbols, actual.symbols),
            ("shape-classes", self.shape_classes, actual.shape_classes),
            ("distinct-keys", self.keys_distinct, actual.keys_distinct),
            ("inside-targets", self.inside_targets, actual.inside_targets),
            ("exact-floats", self.exact_floats, actual.exact_floats),
            ("flow-words", self.flow_words, actual.flow_words),
        ]
    }
}

/// Generate the growth workload's input bytes and token boundaries.
pub(crate) fn growth_source(count: u32) -> (Vec<u8>, Vec<(u32, u32)>) {
    let units = usize::try_from(count).unwrap_or(usize::MAX);
    let mut source_buf = Vec::with_capacity(units.saturating_mul(16_usize));
    let mut spans = Vec::with_capacity(units);
    for idx in 0_usize..units {
        let start = u32::try_from(source_buf.len()).unwrap_or(u32::MAX);
        let token = format!("item_{idx:04} ");
        source_buf.extend_from_slice(token.as_bytes());
        let end = start.saturating_add(9_u32);
        spans.push((start, end));
    }

    (source_buf, spans)
}

/// Describe each non-token occurrence by its kind and ordered child representatives.
pub(crate) fn describe_key(
    keys: &impl Keys,
    elements: &Elements,
    at: Position,
    index: &mut RetainedKeyIndex<Position, ShapeWord>,
    assigned: &[StructuralKeySlot],
) -> KeyStep {
    let reads = author_fixture::reads();
    if u16::from(reads.flags_at(elements, at)) & u16::from(Flags::TOKEN) != 0 {
        return KeyStep::Skipped;
    }
    if keys.push_key_word(index, ShapeWord::Kind(reads.kind_at(elements, at)))
        == KeyWordPush::IndexPartial
    {
        return KeyStep::Refused;
    }
    for child in reads.children(elements, at) {
        let Ok(slot) = usize::try_from(u32::from(child)) else {
            return KeyStep::Refused;
        };
        if let Some(StructuralKeySlot::Class(rep)) = assigned.get(slot)
            && keys.push_key_word(
                index,
                ShapeWord::Child {
                    field: FieldCode::NO_FIELD,
                    child: *rep,
                },
            ) == KeyWordPush::IndexPartial
        {
            return KeyStep::Refused;
        }
    }
    KeyStep::Built
}

/// Compare every class, including positions with no structural class, in source order.
pub(crate) fn verify_keys(
    classes: &[StructuralKeySlot],
    expected: &[Option<u32>],
) -> Result<(), ReplayError> {
    classes
        .iter()
        .map(|rep| match rep {
            StructuralKeySlot::Skipped => None,
            StructuralKeySlot::Class(pos) => Some(u32::from(*pos)),
        })
        .eq(expected.iter().copied())
        .then_some(())
        .ok_or_else(|| ReplayError::new("structural key representatives differ"))
}

/// Compare the cold shape index against the captured independent class vector.
pub(crate) fn verify_shapes(
    elements: &Elements,
    classes: PreparedShapes<'_>,
    expected: &[Option<u32>],
) -> Result<(), ReplayError> {
    match classes {
        PreparedShapes::Ready(classes) => {
            let reads = author_fixture::reads();
            let shapes = ryo_language::factory::new(Off).shapes();
            let actual =
                reads
                    .positions(elements)
                    .map(|pos| match shapes.shape_class_at(&classes, pos) {
                        ShapeClass::Class(rep) => Some(u32::from(rep)),
                        ShapeClass::Unclassed => None,
                    });
            actual
                .eq(expected.iter().copied())
                .then_some(())
                .ok_or_else(|| ReplayError::new("shape representatives differ"))
        }
        PreparedShapes::IncompleteSyntax | PreparedShapes::Partial => {
            Err(ReplayError::new("missing complete shape index"))
        }
    }
}

/// Prepared state for one `AuthorReplay` iteration.
pub(crate) struct AuthorPrepared {
    /// Decoded multi-file corpus fixture.
    pub(crate) fixture: LanguageFixture,
    /// Retained element table reused across files.
    pub(crate) elements: Elements,
    /// Retained symbol table reused across files.
    pub(crate) symbols: Symbols,
    /// Retained expression-shape index reused across files.
    pub(crate) shapes: ShapeIndex,
    /// Retained structural key index reused across files.
    pub(crate) keys: RetainedKeyIndex<Position, u32>,
}

impl From<LanguageFixture> for AuthorPrepared {
    fn from(fixture: LanguageFixture) -> Self {
        Self {
            fixture,
            elements: Elements::default(),
            symbols: Symbols::default(),
            shapes: ShapeIndex::default(),
            keys: RetainedKeyIndex::default(),
        }
    }
}
