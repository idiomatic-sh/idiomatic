//! Replay case measuring `VerificationService` invariant verification and deep probes.

use instrumentation::Off;
use ryo_parser::parser::interface::{ParserServicePort, ParserSessionServicePort};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::interface::TreeServicePort as _;
use ryo_parser::tree::schema::SourceOffset;
use ryo_parser::tree::types::{
    BufferCapacity, BuilderCapacity, FlatTreeBuilder, ParsedTree, ParserSource, SourceSpan,
};
use ryo_parser::verification::interface::VerificationServicePort as _;
use ryo_parser::verification::schema::{ProbeNestingDepth, SHALLOW_NESTING_DEPTH};
use ryo_parser::verification::types::ParserContractSamples;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError, Suite,
};
use std::path::Path;
use std::str;

/// Synthetic AST kind used by the verification replay parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum ReplayKind {
    /// Root node.
    Root,
    /// Leaf atom node.
    Atom,
}

/// Synthetic AST field used by the verification replay parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum ReplayField {
    /// No parent field role.
    None,
}

/// Reusable storage for [`ReplayParser`].
struct ReplayStorage {
    /// Flat tree builder reused across parses.
    builder: FlatTreeBuilder<ReplayKind, ReplayField>,
}

/// Minimal parser used for verification replay benchmarking.
struct ReplayParser;

/// Active parse session borrowing [`ReplayStorage`].
struct ReplaySession<'a>(&'a mut ReplayStorage);

impl<'a> From<(&'a ReplayParser, &'a mut ReplayStorage)> for ReplaySession<'a> {
    fn from((_, storage): (&'a ReplayParser, &'a mut ReplayStorage)) -> Self {
        Self(storage)
    }
}

impl ParserSessionServicePort<ReplayKind, ReplayField, ()> for ReplaySession<'_> {
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, ReplayKind, ReplayField, ()>, ParseError> {
        self.reset_storage();
        let tree_svc = ryo_parser::tree::factory::new(Off);
        let text = source.as_ref();
        if text.contains('!') {
            return Err(ParseError::Syntax {
                start: 0_u32,
                end: 1_u32,
                message: "unexpected bang",
            });
        }
        let end = SourceOffset::try_from(text.len())?;
        let root = tree_svc.open_node(
            &mut self.0.builder,
            ReplayKind::Root,
            ReplayField::None,
            SourceOffset::ZERO,
        )?;
        if !text.is_empty() {
            let _atom = tree_svc.push_leaf(
                &mut self.0.builder,
                ReplayKind::Atom,
                ReplayField::None,
                SourceSpan::range(SourceOffset::ZERO, end),
            )?;
        }
        let _closed = tree_svc.close_node(&mut self.0.builder, root, end)?;
        let validated = tree_svc.finish_builder(&mut self.0.builder, source)?;
        Ok(ParsedTree {
            tree: validated.as_flat_tree(),
            extra: (),
        })
    }

    fn retained_capacity(&self) -> BufferCapacity {
        self.0.builder.retained_capacity()
    }

    fn reset_storage(&mut self) {
        let tree_svc = ryo_parser::tree::factory::new(Off);
        tree_svc.reset_builder(
            &mut self.0.builder,
            BuilderCapacity {
                nodes: BufferCapacity::from(64_usize),
                frames: BufferCapacity::from(16_usize),
            },
        );
    }
}

impl ParserServicePort for ReplayParser {
    type Kind = ReplayKind;
    type Field = ReplayField;
    type Storage = ReplayStorage;
    type Extra = ();
    type Session<'a> = ReplaySession<'a>;

    fn storage(&self) -> Self::Storage {
        let tree_svc = ryo_parser::tree::factory::new(Off);
        ReplayStorage {
            builder: tree_svc.empty_builder(),
        }
    }
}

/// Replay case executing `VerificationService` operations.
pub(crate) struct VerificationReplay;

/// Prepared input for [`VerificationReplay`].
pub(crate) struct PreparedVerification {
    /// Measurement kit bound to the service.
    kit: RecordingKit,
    /// Sample source text loaded from capture.
    sample: Box<str>,
}

impl ReplayCase<RecordingKit> for VerificationReplay {
    const OPERATION: OperationId = OperationId::new("parser.verification");
    type Prepared = PreparedVerification;
    type Expected = usize;
    type Output<'a> = usize;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let sample = str::from_utf8(capture.file("input.txt")?)
            .map_err(|err| ReplayError::new(format!("non-UTF-8 input: {err}")))?
            .trim();
        let expected: usize = str::from_utf8(capture.file("answer.txt")?)
            .map_err(|err| ReplayError::new(format!("non-UTF-8 answer: {err}")))?
            .trim()
            .parse()
            .map_err(|err| ReplayError::new(format!("invalid expected count: {err}")))?;
        Ok(Preparation {
            prepared: PreparedVerification {
                kit,
                sample: Box::from(sample),
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let service = ryo_parser::factory::new(state.kit.clone(), ReplayParser);
        let valid = [ParserSource::from(state.sample.as_ref())];
        let malformed = [ParserSource::from("!")];
        let samples = ParserContractSamples {
            valid_samples: &valid,
            malformed_samples: &malformed,
            deep_valid_250: ParserSource::from(state.sample.as_ref()),
            deep_valid_1000: ParserSource::from(state.sample.as_ref()),
            deep_unclosed_250: ParserSource::from("!"),
            deep_unclosed_1000: ParserSource::from("!"),
            huge_valid_sample: ParserSource::from(state.sample.as_ref()),
            small_valid_sample: ParserSource::from("a"),
            max_retained_capacity: BufferCapacity::from(80_usize),
        };
        let depth = ProbeNestingDepth::from(SHALLOW_NESTING_DEPTH);
        if service
            .check_deep_valid(depth, samples.deep_valid_250)
            .is_err()
            || service
                .check_deep_unclosed(depth, samples.deep_unclosed_250)
                .is_err()
        {
            return 0_usize;
        }
        match service.check_parser_invariants(&samples) {
            Ok(()) => 1_usize,
            Err(_) => 0_usize,
        }
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "verified",
            if actual == *expected {
                Ok(())
            } else {
                Err(ReplayError::new(format!(
                    "expected {expected}, got {actual}"
                )))
            },
        );
    }
}

/// Run the verification replay suite against `manifest`.
///
/// # Errors
/// Returns [`ReplayError`] when fixture loading or replay verification fails.
pub(crate) fn run(suite: &mut Suite, manifest: &Path) -> Result<(), ReplayError> {
    suite.run::<VerificationReplay>(manifest)
}
