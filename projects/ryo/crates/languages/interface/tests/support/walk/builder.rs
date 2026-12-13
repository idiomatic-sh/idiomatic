//! Worker-bound walk requests with separately decoded answers.
use crate::language_capture::{FixtureEvent, FixtureFile, check_operation_count};
use ryo_language::walk::service::FillKeyService;
use ryo_language::{Column, Count, TokenLinkColumn};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};

/// Select one typed arm in the supplied declaration order without invoking a provider.
pub(crate) struct KeyReplay;
impl ReplayCase<RecordingKit> for KeyReplay {
    const OPERATION: OperationId = OperationId::new("language.walk.match_key");
    type Prepared = ([Column; 2], Column, ComponentKit);
    type Expected = usize;
    type Output<'a> = Count;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let column = |name: &str| match name {
            "source" => Ok(Column::TokenLink(TokenLinkColumn::Source)),
            "target" => Ok(Column::TokenLink(TokenLinkColumn::Target)),
            _ => Err(ReplayError::new(format!("unknown token-link key {name}"))),
        };
        let request = str::from_utf8(capture.file("columns.txt")?)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let [first, second, requested]: [&str; 3] = request
            .split_whitespace()
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|tokens: Vec<_>| {
                ReplayError::new(format!("expected two arms and a request, got {tokens:?}"))
            })?;
        let expected = str::from_utf8(capture.file("expected.txt")?)
            .map_err(|err| ReplayError::new(err.to_string()))?
            .trim()
            .parse::<usize>()
            .map_err(|err| ReplayError::new(err.to_string()))?;
        Ok(Preparation {
            prepared: (
                [column(first)?, column(second)?],
                column(requested)?,
                kit.at_point("ryo_language::walk::service::FillKeyService.key_ordinal"),
            ),
            expected,
        })
    }

    fn run((declared, requested, kit): &mut Self::Prepared) -> Self::Output<'_> {
        FillKeyService::new(kit).key_ordinal(declared, *requested)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "key-ordinal",
            (usize::from(actual) == *expected)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!("expected arm {expected}, observed {actual:?}"))
                }),
        );
    }
}

/// Builds a synthetic `FixtureFile` for Divan growth batch visits.
pub(crate) fn synthetic_walk_file(idx: u32) -> FixtureFile {
    let source = b"fn alpha(beta, gamma) { return delta }".to_vec();
    let events = vec![
        FixtureEvent::EnterNode {
            kind: 0_u16,
            start: 0_u32,
        },
        FixtureEvent::EnterNode {
            kind: 1_u16,
            start: 0_u32,
        },
        FixtureEvent::Token {
            kind: 2_u16,
            start: 3_u32,
            end: 8_u32,
        },
        FixtureEvent::Token {
            kind: 2_u16,
            start: 9_u32,
            end: 13_u32,
        },
        FixtureEvent::Token {
            kind: 2_u16,
            start: 15_u32,
            end: 20_u32,
        },
        FixtureEvent::Token {
            kind: 2_u16,
            start: 31_u32,
            end: 36_u32,
        },
        FixtureEvent::LeaveNode { end: 38_u32 },
        FixtureEvent::LeaveNode { end: 38_u32 },
    ];
    FixtureFile {
        path: format!("src/mod_{idx:04}.py"),
        source,
        events,
        targets: Vec::new(),
        floats: Vec::new(),
        links: vec![(2_u32, 3_u32), (3_u32, 4_u32), (4_u32, 5_u32)],
    }
}
