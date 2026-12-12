// ignore: idiomatic.arch/file-length - domain-benchmarks closes benches/suites/ to one file per service, so author holds the shared RYOLNG01 capture decoder, AuthorReplay, and its Divan growth workload together
//! Replay and synthetic growth workloads for `author`, plus the shared `RYOLNG01` fixture decoder.

use divan::Bencher;
use instrumentation::Instruments;
use ryo_language::author::service::AuthorService;
use ryo_language::{
    Builders as _, ByteSlice, CellWord, Decoded as _, DecodedText, ElementReads as _, Elements,
    ExpansionId, ExpansionMarks as _, Files as _, Flag, FloatBits, FloatBuffer, Flow as _,
    FlowEdgeKind, FlowStepKind, Keys as _, KindBits, ManifestName, NO_FIELD, NO_SYMBOL, NameNote,
    NameText, Names as _, Noted, Notes as _, ObservedEntries, Offset, PlaceLookup, Position,
    PreparedShapes, PrimaryFileRole, ProjectContext as _, PropertyId, ReportText, RetainedKeyIndex,
    ShapeClass, ShapeExtent, ShapeIndex, ShapeStep, ShapeWord, Shapes as _, SourcePath,
    SymbolTable as _, SymbolText, Symbols, TableBuilder, TargetReach, Targets as _, Trees as _,
    WrittenTarget,
};
use ryo_relations::{Name, PlaceNumber, TextHash};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::hint::black_box;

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
    author_elements: u64,
    /// Total interned symbols accumulated by `AuthorReplay`.
    author_symbols: u64,
    /// Total nodes assigned an expression shape class by `AuthorReplay`.
    author_shape_classes: u64,
    /// Total distinct structural keys interned by `AuthorReplay`.
    author_keys_distinct: u64,
    /// Total internal targets classified by `AuthorReplay`.
    author_inside_targets: u64,
    /// Total exact binary64 literals detected by `AuthorReplay`.
    author_exact_floats: u64,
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
        let raw: [u8; 2] =
            self.take(2_usize)?
                .try_into()
                .map_err(|error: std::array::TryFromSliceError| {
                    ReplayError::new(format!("short u16: {error}"))
                })?;
        Ok(u16::from_le_bytes(raw))
    }

    /// Reads one little-endian `u32`.
    fn read_u32(&mut self) -> Result<u32, ReplayError> {
        let raw: [u8; 4] =
            self.take(4_usize)?
                .try_into()
                .map_err(|error: std::array::TryFromSliceError| {
                    ReplayError::new(format!("short u32: {error}"))
                })?;
        Ok(u32::from_le_bytes(raw))
    }

    /// Reads one little-endian `u64`.
    fn read_u64(&mut self) -> Result<u64, ReplayError> {
        let raw: [u8; 8] =
            self.take(8_usize)?
                .try_into()
                .map_err(|error: std::array::TryFromSliceError| {
                    ReplayError::new(format!("short u64: {error}"))
                })?;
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

/// Observed totals from one `AuthorReplay` run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AuthorObserved {
    /// Total elements built across all corpus files.
    elements: u64,
    /// Total interned symbols across all corpus files.
    symbols: u64,
    /// Total nodes assigned an expression shape class.
    shape_classes: u64,
    /// Total distinct structural keys interned across files.
    keys_distinct: u64,
    /// Total internal link targets resolved.
    inside_targets: u64,
    /// Total exact binary64 float literals verified.
    exact_floats: u64,
    /// Non-empty flow vocabulary words checked.
    flow_words: u64,
}

/// Prepared state for one `AuthorReplay` iteration.
pub(crate) struct AuthorPrepared {
    /// Decoded multi-file corpus fixture.
    fixture: LanguageFixture,
    /// Retained element table reused across files.
    elements: Elements,
    /// Retained symbol table reused across files.
    symbols: Symbols,
    /// Retained expression-shape index reused across files.
    shapes: ShapeIndex,
    /// Retained structural key index reused across files.
    keys: RetainedKeyIndex<Position, u32>,
}

/// Runs `BuildersService` events for one file into `elements` and `symbols`.
fn populate_file(elements: &mut Elements, symbols: &mut Symbols, file: &FixtureFile) {
    let builders = AuthorService::builders();
    builders.clear_elements(elements);
    let mut table =
        builders.table_builder(elements, symbols, ByteSlice::from(file.source.as_slice()));
    for event in &file.events {
        match event {
            FixtureEvent::EnterNode { kind, start } => {
                builders.enter_node(&mut table, KindBits::from(*kind), Offset::from(*start));
            }
            FixtureEvent::Token { kind, start, end } => {
                builders.token(
                    &mut table,
                    KindBits::from(*kind),
                    Offset::from(*start),
                    Offset::from(*end),
                );
            }
            FixtureEvent::DecodedToken {
                kind,
                start,
                end,
                decoded,
            } => {
                builders.decoded_token(
                    &mut table,
                    KindBits::from(*kind),
                    Offset::from(*start),
                    Offset::from(*end),
                    NameText::from(decoded.as_str()),
                );
            }
            FixtureEvent::NodeProperty { property, value } => {
                builders.node_property(
                    &mut table,
                    PropertyId::from(*property),
                    NameText::from(value.as_str()),
                );
            }
            FixtureEvent::LeaveNode { end } => {
                builders.leave_node(&mut table, Offset::from(*end));
            }
            FixtureEvent::Diagnose {
                start,
                end,
                message,
            } => {
                builders.diagnose(
                    &mut table,
                    ReportText::from(message.as_str()),
                    Offset::from(*start),
                    Offset::from(*end),
                );
            }
        }
    }
}

/// Exercises `ShapesService` and `KeysService` over the built `elements` of one file.
fn index_shapes_and_keys(
    elements: &Elements,
    shapes: &mut ShapeIndex,
    keys: &mut RetainedKeyIndex<Position, u32>,
) -> (u64, u64) {
    let reads = AuthorService::element_reads();
    let shape_svc = AuthorService::shapes();
    let key_svc = AuthorService::keys();

    shape_svc.clear_shapes(shapes);
    let mut classed = 0_u64;
    let prepared = shape_svc.prepare_shapes(shapes, elements, ShapeExtent::OwnTree, |at, key| {
        let kind = reads.kind_at(elements, at);
        shape_svc.push_shape_word(key, ShapeWord::Kind(kind));
        for child in reads.children(elements, at) {
            if let ShapeClass::Class(rep) = shape_svc.child_class(key, child) {
                shape_svc.push_shape_word(
                    key,
                    ShapeWord::Child {
                        field: NO_FIELD,
                        child: rep,
                    },
                );
            } else {
                let text = reads.text_at(elements, child);
                if text != NO_SYMBOL {
                    shape_svc.push_shape_word(key, ShapeWord::Identifier(text));
                }
            }
        }
        ShapeStep::Built
    });
    if let PreparedShapes::Ready(classes) = prepared {
        for pos in reads.positions(elements) {
            if matches!(
                shape_svc.shape_class_at(&classes, pos),
                ShapeClass::Class(_)
            ) {
                classed = classed.saturating_add(1_u64);
            }
        }
    }

    let mut distinct = 0_u64;
    for pos in reads.positions(elements) {
        key_svc.clear_keys(keys);
        let kind_word = u32::from(u16::from(reads.kind_at(elements, pos)));
        let _push_kind = key_svc.push_key_word(keys, kind_word);
        let text_word = u32::from(reads.text_at(elements, pos));
        let _push_text = key_svc.push_key_word(keys, text_word);
        let rep = key_svc.intern_key(keys, pos);
        if rep == pos {
            distinct = distinct.saturating_add(1_u64);
        }
    }
    (classed, distinct)
}

/// Verifies per-element structural reads, composite names, notes, and decoded lookups for one file.
fn verify_file_elements(elements: &Elements, symbols: &mut Symbols, source: ByteSlice<'_>) {
    let reads = AuthorService::element_reads();
    let sym_svc = AuthorService::symbol_table();
    let name_svc = AuthorService::names();
    let note_svc = AuthorService::notes();
    let decoded_svc = AuthorService::decoded();

    assert_eq!(
        usize::from(reads.diagnostic_count(elements)),
        reads.diagnostics(elements).count(),
        "diagnostic_count matches diagnostics iterator length"
    );
    let mut noted_any = false;
    let total_elements = u32::from(reads.end_of(elements));
    for pos in reads.positions(elements) {
        let start = reads.start_at(elements, pos);
        let end = reads.end_at(elements, pos);
        assert!(
            u32::from(start) <= u32::from(end),
            "element span start precedes or equals end"
        );
        let flags = reads.flags_at(elements, pos);
        let last = reads.last_at(elements, pos);
        assert!(
            u32::from(last) >= u32::from(pos) && u32::from(last) <= total_elements,
            "last_at bounds subtree within element table"
        );
        let ordinal = reads.ordinal_at(elements, pos);
        assert!(
            u32::from(ordinal) <= total_elements,
            "ordinal_at stays within element table"
        );
        let parent = reads.parent_at(elements, pos);
        assert!(
            u32::from(parent) <= u32::from(pos),
            "parent_at precedes or equals child position"
        );
        let first_tok = reads.first_token_text(elements, pos);
        assert_eq!(
            (flags, first_tok),
            (
                reads.flags_at(elements, pos),
                reads.first_token_text(elements, pos)
            ),
            "flags_at and first_token_text are deterministic"
        );
        let text = reads.text_at(elements, pos);
        if text != NO_SYMBOL {
            let start_name = name_svc.begin_name(symbols);
            name_svc.push_name(symbols, source, text);
            name_svc.push_text(symbols, NameText::from("::ref"));
            let composite = name_svc.end_name(symbols, source, start_name);
            note_svc.note_word(symbols, CellWord::from(u64::from(u32::from(composite))));
            noted_any = true;
            assert!(
                matches!(
                    sym_svc.text_of(symbols, source, composite),
                    SymbolText::Text(spelled) if <&str>::from(spelled).ends_with("::ref")
                ),
                "composite symbol text preserves appended suffix"
            );
        }
        let decoded: DecodedText<'_> = decoded_svc.decoded_at(elements, pos);
        assert!(
            matches!(decoded, DecodedText::Unrecorded | DecodedText::Text(_)),
            "decoded_at yields a valid DecodedText variant"
        );
        let prop: DecodedText<'_> = decoded_svc.property_at(elements, pos, PropertyId::from(8_u16));
        assert!(
            matches!(prop, DecodedText::Unrecorded | DecodedText::Text(_)),
            "property_at yields a valid DecodedText variant"
        );
    }
    if noted_any {
        assert_eq!(
            note_svc.has_noted_words(symbols),
            Noted::Words,
            "has_noted_words reports Words after note_word"
        );
    }
}

/// Exercises `NamesService`, `NotesService`, `SymbolTableService`, `TargetsService`,
/// `DecodedService`, and `FlowService` for one corpus file.
fn exercise_file_services(
    elements: &Elements,
    symbols: &mut Symbols,
    file: &FixtureFile,
    fixed_names: &[String],
) -> (u64, u64, u64) {
    let sym_svc = AuthorService::symbol_table();
    let note_svc = AuthorService::notes();
    let target_svc = AuthorService::targets();
    let decoded_svc = AuthorService::decoded();
    let flow_svc = AuthorService::flow();
    let source = ByteSlice::from(file.source.as_slice());

    for (idx, fixed) in fixed_names.iter().enumerate() {
        let code = KindBits::from(u16::try_from(idx).unwrap_or(u16::MAX));
        let sym = sym_svc.vocabulary_symbol(symbols, source, code, NameText::from(fixed.as_str()));
        let expected_note = NameNote::from(u32::try_from(idx).unwrap_or(u32::MAX));
        note_svc.set_note(symbols, sym, expected_note);
        assert_eq!(
            note_svc.note_of(symbols, sym),
            expected_note,
            "note_of returns note stored by set_note"
        );
    }

    verify_file_elements(elements, symbols, source);

    let mut inside_targets = 0_u64;
    let located = SourcePath::from(file.path.as_str());
    for target in &file.targets {
        let written = WrittenTarget(NameText::from(target.as_str()));
        if target_svc.reach_of(written) == TargetReach::Inside {
            inside_targets = inside_targets.saturating_add(1_u64);
        }
        let resolved = target_svc.resolve_target(located, written);
        assert!(
            !resolved.as_ref().is_empty(),
            "resolve_target yields non-empty path"
        );
    }

    let mut exact_floats = 0_u64;
    let mut float_buf = FloatBuffer::default();
    for (written, bits_raw) in &file.floats {
        let bits = FloatBits::from(*bits_raw);
        let canonical = decoded_svc.binary64_text(bits, &mut float_buf);
        assert!(
            !<&str>::from(canonical).is_empty(),
            "binary64_text produces non-empty canonical spelling"
        );
        if decoded_svc.exact_digits(NameText::from(written.as_str()), bits) == Flag::Raised {
            exact_floats = exact_floats.saturating_add(1_u64);
        }
    }

    let edge_word = flow_svc.flow_edge_word(FlowEdgeKind::Normal);
    let step_word = flow_svc.flow_step_word(FlowStepKind::Statement);
    let flow_words =
        u64::from(!<&str>::from(edge_word).is_empty() && !<&str>::from(step_word).is_empty());

    (inside_targets, exact_floats, flow_words)
}

/// Emits a filler token across uncovered source gaps for lossless tree coverage.
fn emit_gap(builder: &mut TableBuilder<'_>, from: Offset, to: Offset) {
    AuthorService::builders().token(builder, KindBits::from(3_u16), from, to);
}

/// Builds a scratch lossless tree, attaches a formatted scalar property, and exercises expansion marks.
fn build_lossless_scratch(
    scratch_elements: &mut Elements,
    scratch_symbols: &mut Symbols,
    source: ByteSlice<'_>,
    source_len: usize,
) -> Offset {
    let builders = AuthorService::builders();
    let marks = AuthorService::expansion_marks();
    let trees_svc = AuthorService::trees();
    let end_offset = Offset::from(u32::try_from(source_len).unwrap_or(u32::MAX));
    let mid_offset = Offset::from(u32::from(end_offset).min(1_u32));
    let mut tb = builders.table_builder(scratch_elements, scratch_symbols, source);
    let mut gap = emit_gap;
    {
        let mut lossless = trees_svc.lossless(&mut tb, Offset::from(0_u32));
        trees_svc.lossless_enter(
            &mut lossless,
            KindBits::from(0_u16),
            Offset::from(0_u32),
            &mut gap,
        );
        trees_svc.lossless_token(
            &mut lossless,
            KindBits::from(1_u16),
            Offset::from(0_u32),
            mid_offset,
            &mut gap,
        );
        trees_svc.lossless_decoded_token(
            &mut lossless,
            KindBits::from(2_u16),
            mid_offset,
            end_offset,
            NameText::from("decoded"),
            &mut gap,
        );
        trees_svc.fill_to(&mut lossless, end_offset, &mut gap);
        trees_svc.lossless_leave(&mut lossless, end_offset, &mut gap);
    }
    builders.enter_node(&mut tb, KindBits::from(0_u16), Offset::from(0_u32));
    let formatted = builders.node_property_fmt(
        &mut tb,
        PropertyId::from(1_u16),
        format_args!("fmt-{source_len}"),
    );
    assert_eq!(formatted, Ok(()), "node_property_fmt succeeds on open node");
    builders.leave_node(&mut tb, mid_offset);
    marks.adopt(&mut tb, Position::from(0_u32));
    builders.token(
        &mut tb,
        KindBits::from(1_u16),
        Offset::from(0_u32),
        mid_offset,
    );
    marks.release(&mut tb);
    marks.mark_expansion(
        &mut tb,
        Position::from(0_u32),
        Position::from(0_u32),
        ExpansionId::from(1_u32),
    );
    mid_offset
}

/// Exercises remaining `AuthorService` contracts (`Builders::node_property_fmt`, `ExpansionMarks`,
/// `Files`, `Names::{derived_of,places_of,push_span}`, `ProjectContext::receipt`,
/// `SymbolTable::{clear_symbols,place_of}`, and `Trees`) on scratch buffers without altering
/// oracle counts.
fn exercise_author_contract_coverage(file: &FixtureFile) {
    let decoded_svc = AuthorService::decoded();
    let reads = AuthorService::element_reads();
    let files_svc = AuthorService::files();
    let name_svc = AuthorService::names();
    let project_ctx = AuthorService::project_context();
    let sym_svc = AuthorService::symbol_table();
    let trees_svc = AuthorService::trees();

    let source = ByteSlice::from(file.source.as_slice());
    let readable = trees_svc.readable_text(source);
    assert!(
        <&str>::from(readable.0).len() <= file.source.len(),
        "readable_text prefix cannot exceed raw source bytes"
    );
    let role = files_svc.primary_role_from_manifests(
        SourcePath::from(file.path.as_str()),
        [ManifestName::literal(b"Cargo.toml")].into_iter(),
    );
    let expected_role = if file.path.ends_with("Cargo.toml") {
        PrimaryFileRole::Configuration
    } else {
        PrimaryFileRole::Source
    };
    assert_eq!(
        role, expected_role,
        "primary_role_from_manifests classifies manifest vs source role"
    );
    let observed_entries = ObservedEntries::default();
    let receipt = project_ctx.receipt(&observed_entries);
    assert!(
        receipt.is_empty(),
        "empty ObservedEntries yields empty receipt"
    );

    let mut scratch_elements = Elements::default();
    let mut scratch_symbols = Symbols::default();
    sym_svc.clear_symbols(&mut scratch_symbols);
    let mid_offset = build_lossless_scratch(
        &mut scratch_elements,
        &mut scratch_symbols,
        source,
        file.source.len(),
    );
    let scratch_end = reads.end_of(&scratch_elements);
    assert!(
        u32::from(scratch_end) >= 4_u32,
        "lossless scratch build records root, tokens, and property node"
    );
    let expected_prop = format!("fmt-{}", file.source.len());
    let has_formatted_prop = reads.positions(&scratch_elements).any(|pos| {
        decoded_svc.property_at(&scratch_elements, pos, PropertyId::from(1_u16))
            == DecodedText::Text(NameText::from(expected_prop.as_str()))
    });
    assert!(
        has_formatted_prop,
        "node_property_fmt scalar value round-trips via decoded::property_at"
    );
    let start = name_svc.begin_name(&scratch_symbols);
    name_svc.push_span(
        &mut scratch_symbols,
        source,
        Offset::from(0_u32),
        mid_offset,
    );
    name_svc.push_text(&mut scratch_symbols, NameText::from("::span"));
    let span_sym = name_svc.end_name(&mut scratch_symbols, source, start);
    assert_ne!(
        span_sym, NO_SYMBOL,
        "push_span + push_text interns a non-empty derived symbol"
    );
    assert!(
        matches!(
            sym_svc.text_of(&scratch_symbols, source, span_sym),
            SymbolText::Text(spelled) if <&str>::from(spelled).ends_with("::span")
        ),
        "derived symbol text ends with appended ::span suffix"
    );
    let derived = name_svc.derived_of(&scratch_symbols);
    assert!(
        <&[u8]>::from(derived.as_slice()).len() >= "::span".len(),
        "derived arena retains pushed span + suffix bytes"
    );
    let places = name_svc.places_of(&scratch_symbols);
    let expected_place = places
        .first()
        .copied()
        .map_or(PlaceLookup::NoFilePlace, PlaceLookup::Found);
    let place = sym_svc.place_of(
        Name {
            hash: TextHash::from(0_u64),
            place: PlaceNumber::from(0_u32),
        },
        places,
        &scratch_symbols,
    );
    assert_eq!(
        place, expected_place,
        "place_of resolves place 0 against places_of slice"
    );
}

/// Replay `AuthorService` across all files in each of the four standard corpora.
pub(crate) struct AuthorReplay;

impl<I: Instruments> ReplayCase<I> for AuthorReplay {
    const OPERATION: OperationId = OperationId::new("language.author.build_and_index");
    type Prepared = AuthorPrepared;
    type Expected = AuthorObserved;
    type Output<'a> = AuthorObserved;

    fn prepare(
        capture: &Capture,
        _kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = decode_capture(capture)?;
        check_operation_count(
            capture,
            <Self as ReplayCase<I>>::OPERATION,
            fixture.files.len(),
        )?;
        let expected = AuthorObserved {
            elements: fixture.expected.author_elements,
            symbols: fixture.expected.author_symbols,
            shape_classes: fixture.expected.author_shape_classes,
            keys_distinct: fixture.expected.author_keys_distinct,
            inside_targets: fixture.expected.author_inside_targets,
            exact_floats: fixture.expected.author_exact_floats,
            flow_words: u64::try_from(fixture.files.len()).unwrap_or(u64::MAX),
        };
        Ok(Preparation {
            prepared: AuthorPrepared {
                fixture,
                elements: Elements::default(),
                symbols: Symbols::default(),
                shapes: ShapeIndex::default(),
                keys: RetainedKeyIndex::default(),
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let reads = AuthorService::element_reads();
        let name_svc = AuthorService::names();
        let mut observed = AuthorObserved::default();
        for file in &state.fixture.files {
            populate_file(&mut state.elements, &mut state.symbols, file);
            let file_elements = u64::from(u32::from(reads.end_of(&state.elements)));
            observed.elements = observed.elements.saturating_add(file_elements);

            let (classed, distinct) =
                index_shapes_and_keys(&state.elements, &mut state.shapes, &mut state.keys);
            observed.shape_classes = observed.shape_classes.saturating_add(classed);
            observed.keys_distinct = observed.keys_distinct.saturating_add(distinct);

            let (inside, exact, flow) = exercise_file_services(
                &state.elements,
                &mut state.symbols,
                file,
                &state.fixture.fixed_names,
            );
            observed.inside_targets = observed.inside_targets.saturating_add(inside);
            observed.exact_floats = observed.exact_floats.saturating_add(exact);
            observed.flow_words = observed.flow_words.saturating_add(flow);
            let file_symbols =
                u64::try_from(usize::from(name_svc.name_count(&state.symbols))).unwrap_or(u64::MAX);
            observed.symbols = observed.symbols.saturating_add(file_symbols);
        }
        if let Some(first_file) = state.fixture.files.first() {
            exercise_author_contract_coverage(first_file);
        }
        observed
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "elements",
            (actual.elements == expected.elements)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "author elements mismatch: expected {}, observed {}",
                        expected.elements, actual.elements
                    ))
                }),
        );
        checks.check(
            "symbols",
            (actual.symbols == expected.symbols)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "author symbols mismatch: expected {}, observed {}",
                        expected.symbols, actual.symbols
                    ))
                }),
        );
        checks.check(
            "shape-classes",
            (actual.shape_classes == expected.shape_classes)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "author shape_classes mismatch: expected {}, observed {}",
                        expected.shape_classes, actual.shape_classes
                    ))
                }),
        );
        checks.check(
            "distinct-keys",
            (actual.keys_distinct == expected.keys_distinct)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "author keys_distinct mismatch: expected {}, observed {}",
                        expected.keys_distinct, actual.keys_distinct
                    ))
                }),
        );
        checks.check(
            "inside-targets",
            (actual.inside_targets == expected.inside_targets)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "author inside_targets mismatch: expected {}, observed {}",
                        expected.inside_targets, actual.inside_targets
                    ))
                }),
        );
        checks.check(
            "exact-floats",
            (actual.exact_floats == expected.exact_floats)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "author exact_floats mismatch: expected {}, observed {}",
                        expected.exact_floats, actual.exact_floats
                    ))
                }),
        );
        checks.check(
            "flow-words",
            (actual.flow_words == expected.flow_words)
                .then_some(())
                .ok_or_else(|| ReplayError::new("flow vocabulary words differed")),
        );
    }
}

/// Divan growth workload timing `AuthorService` tree build, symbol interning, shapes, keys,
/// targets, and decoded float checks over `count` expression subtrees.
pub(crate) fn build_and_index(bencher: Bencher<'_, '_>, count: u32) {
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
    let total_end = Offset::from(u32::try_from(source_buf.len()).unwrap_or(u32::MAX));
    let mut elements = Elements::default();
    let mut symbols = Symbols::default();
    let mut shapes = ShapeIndex::default();
    let mut keys: RetainedKeyIndex<Position, u32> = RetainedKeyIndex::default();

    bencher.bench_local(|| {
        let builders = AuthorService::builders();
        let source = ByteSlice::from(source_buf.as_slice());
        {
            let mut table = builders.table_builder(&mut elements, &mut symbols, source);
            builders.enter_node(&mut table, KindBits::from(0_u16), Offset::from(0_u32));
            for &(start, end) in &spans {
                builders.enter_node(&mut table, KindBits::from(1_u16), Offset::from(start));
                builders.token(
                    &mut table,
                    KindBits::from(2_u16),
                    Offset::from(start),
                    Offset::from(end),
                );
                builders.leave_node(&mut table, Offset::from(end));
            }
            builders.leave_node(&mut table, total_end);
        }
        let (classed, distinct) = index_shapes_and_keys(&elements, &mut shapes, &mut keys);
        let target_svc = AuthorService::targets();
        let decoded_svc = AuthorService::decoded();
        let mut float_buf = FloatBuffer::default();
        let mut resolved_len = 0_usize;
        for idx in 0_usize..units {
            let resolved = target_svc.resolve_target(
                SourcePath::from("src/module/file.py"),
                WrittenTarget(NameText::from("../common/util.py")),
            );
            resolved_len = resolved_len.saturating_add(resolved.as_ref().len());
            let bits = FloatBits::from(0.5_f64.to_bits());
            let formatted = decoded_svc.binary64_text(bits, &mut float_buf);
            resolved_len = resolved_len
                .saturating_add(<&str>::from(formatted).len())
                .saturating_add(idx & 1_usize);
        }
        let _observed = black_box((classed, distinct, resolved_len));
    });
}
