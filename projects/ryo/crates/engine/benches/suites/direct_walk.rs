//! Replay `direct_walk` and `file_walker` from a checked capture and independent expected trace.

use crate::direct_walk_fixture::{StaticProvider, TraceEntry, TraceVisitor, VisitorRule};
use instrumentation::Off;
use ryo_engine::direct_walk;
use ryo_engine::direct_walk::concepts::file_walker;
use ryo_engine::direct_walk::interface::DirectWalkServicePort as _;
use ryo_engine::direct_walk::schema::{FileSelection, WalkAction};
use ryo_language::connection::errors::WalkError;
use ryo_language::{SyntaxAcceptance, TokenDemand};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};

/// Independently selected replay for `direct_walk` (`INNER = false`) and `file_walker` (`INNER = true`).
pub(crate) struct DirectWalkReplay<const INNER: bool>;

/// Format a comma-separated kind list enclosed in brackets.
fn format_kinds(kinds: &[u16]) -> String {
    let joined = kinds
        .iter()
        .map(u16::to_string)
        .collect::<Vec<_>>()
        .join(",");
    format!("[{joined}]")
}

/// Format one trace entry to match `direct_walk_expected.txt`.
fn format_entry(entry: &TraceEntry) -> String {
    format!(
        "{} {} {} {} {}",
        entry.0,
        entry.1,
        format_kinds(&entry.2),
        format_kinds(&entry.3),
        entry.4
    )
}

impl<const INNER: bool> ReplayCase<RecordingKit> for DirectWalkReplay<INNER> {
    const OPERATION: OperationId = OperationId::new(if INNER {
        "engine.file_walker"
    } else {
        "engine.direct_walk"
    });
    type Prepared = (Vec<u8>, RecordingKit);
    type Expected = Vec<String>;
    type Output<'a> = Result<(SyntaxAcceptance, Vec<TraceEntry>), WalkError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let input = capture.file("source.txt")?.to_vec();
        let oracle = str::from_utf8(capture.file("direct_walk_expected.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let expected: Vec<String> = oracle
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect();
        Ok(Preparation {
            prepared: (input, kit),
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let provider = StaticProvider::tree(2_usize);
        let (visitor, trace) = TraceVisitor::new(VisitorRule {
            file: FileSelection::Parse(
                TokenDemand::NodesOnly,
                ryo_language::walk::concepts::syntax_tree::schema::FlowDemand::Dormant,
            ),
            skip_kind: 2_u16,
            reject_kind: 0_u16,
        });
        let status = if INNER {
            let walker = file_walker::factory::new(
                visitor,
                state
                    .1
                    .at_point("ryo_engine::direct_walk::concepts::file_walker::service"),
            );
            let mut service = direct_walk::factory::new(provider, walker, Off);
            if service.enter_directory("src".into())? != WalkAction::Descend {
                return Err(WalkError::Library);
            }
            service.walk_file("sample".into(), state.0.as_slice().into())?
        } else {
            let walker = file_walker::factory::new(visitor, Off);
            let mut service = direct_walk::factory::new(
                provider,
                walker,
                state.1.at_point("ryo_engine::direct_walk::service"),
            );
            service.walk_file("sample".into(), state.0.as_slice().into())?
        };
        let entries = trace.borrow().clone();
        Ok((status, entries))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let ok = actual.is_ok_and(|(status, entries)| {
            let actual_lines: Vec<String> = entries.iter().map(format_entry).collect();
            status == SyntaxAcceptance::Accepted && actual_lines == *expected
        });
        checks.check(
            "projection",
            if ok {
                Ok(())
            } else {
                Err(ReplayError::new(
                    "direct_walk ordered trace differs from independent expected answer",
                ))
            },
        );
    }
}
