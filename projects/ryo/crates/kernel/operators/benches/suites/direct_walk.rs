//! Independent component replays for `direct_walk` and its `file_walker` subconcept.

use super::direct_match;
use crate::composition::{self, CountingVisitor, FixtureProvider};
use instrumentation::Off;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use ryo_language::{ByteSpan, NameText, Offset, SyntaxAcceptance};
use ryo_operators::direct_walk::concepts::file_walker;
use ryo_operators::direct_walk::concepts::file_walker::interface::FileWalkerServicePort;
use ryo_operators::direct_walk::interface::DirectWalkServicePort;
use ryo_operators::direct_walk::schema::WalkAction;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use std::cell::Cell;
use std::rc::Rc;

/// Exercise all remaining `direct_walk`, `file_walker`, and `TreeConsumerServicePort` contract methods.
pub(crate) fn verify_surface() -> Result<(), ReplayError> {
    let source = b"target";
    let visited = Rc::new(Cell::new(0));
    let mut walker = file_walker::factory::new(
        CountingVisitor {
            selection: composition::parse_selection(),
            visited: Rc::clone(&visited),
        },
        Off,
    );
    let dir_action = FileWalkerServicePort::select_directory(&mut walker, NameText::from("src"))
        .map_err(|error| ReplayError::new(error.to_string()))?;
    if dir_action != WalkAction::Descend {
        return Err(ReplayError::new("expected walker directory descent"));
    }
    let file_sel = FileWalkerServicePort::select_file(&mut walker, NameText::from("sample.rs"))
        .map_err(|error| ReplayError::new(error.to_string()))?;
    if file_sel != composition::parse_selection() {
        return Err(ReplayError::new("expected parse file selection"));
    }
    TreeConsumerServicePort::syntax_diagnostic(
        &mut walker,
        ByteSpan {
            start: Offset(0),
            end: Offset(1),
        },
    );
    TreeConsumerServicePort::finish_unreported(&mut walker);

    let provider = FixtureProvider::for_source(source);
    let mut direct = ryo_operators::direct_walk::factory::new(provider, walker, Off);
    let direct_dir = DirectWalkServicePort::enter_directory(&mut direct, NameText::from("src"))
        .map_err(|error| ReplayError::new(error.to_string()))?;
    if direct_dir != WalkAction::Descend {
        return Err(ReplayError::new("expected direct_walk directory descent"));
    }
    let acceptance = DirectWalkServicePort::walk_file(
        &mut direct,
        NameText::from("sample.rs"),
        ByteSlice::from(source.as_slice()),
    )
    .map_err(|error| ReplayError::new(error.to_string()))?;
    if acceptance != SyntaxAcceptance::Accepted || visited.get() != 2 {
        return Err(ReplayError::new("unexpected direct_walk surface result"));
    }
    Ok(())
}

/// Replay for `src/direct_walk/service.rs`.
pub(crate) struct DirectWalkReplay;

impl ReplayCase<RecordingKit> for DirectWalkReplay {
    const OPERATION: OperationId = OperationId::new("operators.direct_walk");
    type Prepared = (String, RecordingKit);
    type Expected = usize;
    type Output<'a> = Result<usize, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (source, expected) = direct_match::load_text_and_count(capture)?;
        Ok(Preparation {
            prepared: (source, kit),
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let provider = FixtureProvider::for_source(state.0.as_bytes());
        let (visited, parses) = composition::run_direct_walk(
            provider,
            state.0.as_bytes(),
            composition::parse_selection(),
            state.1.clone(),
            Off,
        )
        .map_err(|error| ReplayError::new(error.to_string()))?;
        debug_assert_eq!(
            parses, 1,
            "expected exactly one parse during direct_walk replay"
        );
        Ok(visited)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        direct_match::verify_count(checks, "visited-nodes", *expected, actual);
    }
}

/// Replay for `src/direct_walk/concepts/file_walker/service.rs`.
pub(crate) struct FileWalkerReplay;

impl ReplayCase<RecordingKit> for FileWalkerReplay {
    const OPERATION: OperationId = OperationId::new("operators.direct_walk.file_walker");
    type Prepared = (String, RecordingKit);
    type Expected = usize;
    type Output<'a> = Result<usize, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (source, expected) = direct_match::load_text_and_count(capture)?;
        Ok(Preparation {
            prepared: (source, kit),
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let provider = FixtureProvider::for_source(state.0.as_bytes());
        let (visited, parses) = composition::run_direct_walk(
            provider,
            state.0.as_bytes(),
            composition::parse_selection(),
            Off,
            state.1.clone(),
        )
        .map_err(|error| ReplayError::new(error.to_string()))?;
        debug_assert_eq!(
            parses, 1,
            "expected exactly one parse during direct_walk replay"
        );
        Ok(visited)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        direct_match::verify_count(checks, "visited-nodes", *expected, actual);
    }
}
