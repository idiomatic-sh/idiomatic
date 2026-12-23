//! Replay a three-byte document.
use crate::cursor_fixture::{self, Bytes, Document, Leaves};
use ryo_engine::tree_cursor::concepts::file_visitor::{self, interface::FileVisitorServicePort};
use ryo_engine::tree_cursor::schema::FileSelection;
use ryo_engine::tree_cursor::{factory, interface::TreeCursorServicePort};

use ryo_language::TokenDemand;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::tree_consumer::interface::TreeWalkServicePort as _;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use std::cell::Cell;
/// Verify production cursor traversal from file selection.
pub(crate) struct TreeCursorReplay;
impl ReplayCase<RecordingKit> for TreeCursorReplay {
    const OPERATION: OperationId = OperationId::new("engine.tree_cursor");
    type Prepared = (Vec<u8>, RecordingKit);
    type Expected = usize;
    type Output<'a> = Result<usize, WalkError>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let expected = str::from_utf8(capture.file("expected.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .parse::<usize>()
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let source = capture.file("source.txt")?;
        if cursor_fixture::run(source, instrumentation::Off) != Ok(expected) {
            return Err(ReplayError::new("uninstrumented traversal disagrees"));
        }
        Ok(Preparation {
            prepared: (source.to_vec(), kit),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let count = Cell::new(0);
        let mut cursor = factory::new(
            Bytes,
            file_visitor::factory::new(Leaves(&count), state.1.clone()),
            state.1.clone(),
        );
        TreeCursorServicePort::walk_file(&mut cursor, "bytes".into(), &state.0)?;
        Ok(count.get())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "leaves",
            (actual == Ok(*expected))
                .then_some(())
                .ok_or_else(|| ReplayError::new("wrong leaf count")),
        );
    }
}
/// Exercise traversal of a pre-opened tree independently.
pub(crate) struct FileVisitorReplay;
impl ReplayCase<RecordingKit> for FileVisitorReplay {
    const OPERATION: OperationId = OperationId::new("engine.file_visitor");
    type Prepared = (Vec<u8>, RecordingKit);
    type Expected = usize;
    type Output<'a> = Result<usize, WalkError>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        TreeCursorReplay::prepare(capture, kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let count = Cell::new(0);
        let mut visitor = file_visitor::factory::new(
            Leaves(&count),
            state
                .1
                .at_point("ryo_engine::tree_cursor::concepts::file_visitor::service"),
        );
        deliver(&mut visitor, &state.0)?;
        Ok(count.get())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "leaves",
            (actual == Ok(*expected))
                .then_some(())
                .ok_or_else(|| ReplayError::new("wrong leaf count")),
        );
    }
}
/// Run the same visitor with a pre-opened document.
fn deliver<C>(consumer: &mut C, input: &[u8]) -> Result<(), WalkError>
where
    C: FileVisitorServicePort,
{
    consumer.begin_file();
    let file = "bytes".into();
    assert_eq!(
        consumer.select_file(file)?,
        FileSelection::Parse(TokenDemand::NodesOnly),
        "replay selects the file"
    );
    C::Walk::from((&mut *consumer, &Document(file, input))).walk()?;
    consumer.finish_file();
    Ok(())
}
