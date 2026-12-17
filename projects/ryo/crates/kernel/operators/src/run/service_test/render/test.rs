//! Original rendered, inapplicable, empty, and refused worker batches.
#![cfg(test)]
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_resources::types::CapturePath;
use crate::file_resources::types::OpenFileBytes;
use crate::file_run::{factory as file_run, interface::FileRunServicePort as _};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::RenderSyntaxArguments;
use crate::prepare::types::PlanInput;
use crate::render_rows::interface::RenderRowsServicePort;
use crate::render_rows::types::RenderOutcome;
use crate::render_rows::types::RenderRequest;
use crate::run::types::NodeTable;
use crate::test_tables::TestTable;
use crate::test_worker;
use crate::test_worker::Context;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ShapeColumn};

const SOURCE: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/render/test.rs";

/// Only rendering is replaced. Dictionary lookups and interning retain the worker's actual state.
struct File<'a, Words> {
    context: &'a mut Context<Words>,
    script: Script<'a>,
    acquisitions: usize,
    batches: Vec<Vec<(u32, String)>>,
}
enum Script<'a> {
    Recorded(&'a [RenderOutcome]),
    Extra,
    RefuseAt { at: u32, message: &'a str },
    UnsupportedAt(u32),
}
impl<Words: InternServicePort> RenderRowsServicePort for &mut File<'_, Words> {
    fn render<'a>(
        &mut self,
        requests: impl Iterator<Item = RenderRequest<'a>>,
    ) -> impl Iterator<Item = Result<RenderOutcome, OperatorFault>> {
        let batch = self.batches.push_mut(Vec::new());
        let script = &self.script;
        let context = &mut *self.context;
        let limit = match script {
            Script::Recorded(answers) => answers.len(),
            Script::RefuseAt { .. } | Script::UnsupportedAt(_) | Script::Extra => usize::MAX,
        };
        let extra = matches!(script, Script::Extra).then_some(Ok(RenderOutcome::NotApplicable));
        requests
            .take(limit)
            .enumerate()
            .map(move |(index, request)| {
                let node = u32::from(request.node);
                batch.push((node, request.context.as_ref().to_owned()));
                let answer = match *script {
                    Script::Extra => RenderOutcome::NotApplicable,
                    // take(limit) bounds this index by the number of recorded answers.
                    Script::Recorded(answers) => answers[index],
                    Script::RefuseAt { at, message } if node == at => {
                        return Err(OperatorFault::RenderRefused {
                            refusal: message.to_owned().into(),
                        });
                    }
                    Script::UnsupportedAt(at) if node == at => RenderOutcome::Unsupported(7.into()),
                    Script::RefuseAt { .. } | Script::UnsupportedAt(_)
                        if node.is_multiple_of(3) =>
                    {
                        RenderOutcome::NotApplicable
                    }
                    Script::RefuseAt { .. } | Script::UnsupportedAt(_) => RenderOutcome::Rendered(
                        context.intern_word(node.to_string().as_bytes().into()),
                    ),
                };
                Ok(answer)
            })
            .chain(extra)
    }
}
impl<Words: InternServicePort> FileResourcesServicePort for File<'_, Words> {
    fn find_word(&self, text: TextBytes<'_>) -> TextLookup {
        self.context
            .dictionaries
            .find(&self.context.dictionary, text)
    }
    fn intern_word(&mut self, text: TextBytes<'_>) -> TextId {
        self.context
            .dictionaries
            .intern(&mut self.context.dictionary, text)
    }
    fn words(&self) -> &Dictionary {
        &self.context.dictionary
    }

    type Render<'a>
        = &'a mut Self
    where
        Self: 'a;
    fn path(&self, file: CellWord) -> TextBytes<'_> {
        self.context.path(file)
    }
    fn capture_path(&self, file: CellWord) -> Result<CapturePath, OperatorFault> {
        self.context.capture_path(file)
    }
    fn absent_word(&self) -> TextId {
        self.context.absent_word()
    }
    fn renderer(&mut self) -> Self::Render<'_> {
        self.acquisitions += 1;
        self
    }
    fn source(&self) -> OpenFileBytes<'_> {
        self.context.source()
    }
    fn symbols(&mut self) -> &mut Dictionary {
        self.context.symbols()
    }
}
#[derive(Clone, Copy)]
enum Batch {
    Three,
    Short,
    Long,
    Empty,
    Unsupported,
}
fn source_shape() -> Shape {
    Shape::from(
        ["a", "b", "c", "d", "node"]
            .map(|name| ShapeColumn {
                name: name.to_owned().into(),
                kind: if name == "node" {
                    CellKind::Node
                } else {
                    CellKind::Number
                },
            })
            .to_vec(),
    )
}
fn render_call() -> OperatorCall {
    OperatorCall::RenderSyntax(RenderSyntaxArguments {
        from: 0.into(),
        node: "node".to_owned().into(),
        context: "AttributeReceiver".to_owned().into(),
        output: "rendered".to_owned().into(),
    })
}
fn requested(size: usize) -> Vec<(u32, String)> {
    (0..u32::try_from(size).unwrap())
        .map(|id| (id, String::from("AttributeReceiver")))
        .collect()
}
fn scripted(mode: Batch, first: TextId, last: TextId) -> Vec<RenderOutcome> {
    match mode {
        Batch::Three => vec![
            RenderOutcome::Rendered(first),
            RenderOutcome::NotApplicable,
            RenderOutcome::Rendered(last),
        ],
        Batch::Empty | Batch::Long => Vec::new(),
        Batch::Short => vec![RenderOutcome::Rendered(first)],
        Batch::Unsupported => vec![
            RenderOutcome::Rendered(first),
            RenderOutcome::Unsupported(7.into()),
        ],
    }
}
fn request_batch(mode: Batch, answers: &[RenderOutcome]) -> (usize, Script<'_>) {
    match mode {
        Batch::Short => (2, Script::Recorded(answers)),
        Batch::Long => (2, Script::Extra),
        Batch::Three | Batch::Empty | Batch::Unsupported => {
            (answers.len(), Script::Recorded(answers))
        }
    }
}
fn observed(mode: Batch) -> Result<(), OperatorFault> {
    let shape = source_shape();
    let call = render_call();
    let mut work = test_worker::restore(
        crate::builder::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &call,
        [PlanInput::Hosted(0.into())],
        std::slice::from_ref(&shape),
        vec![],
        Off,
    )?;
    let x = work.context.intern_word(b"x".as_slice().into());
    let z = work.context.intern_word(b"z".as_slice().into());
    let rows = &[
        &[40, 41, 42, 43, 0][..],
        &[44, 45, 46, 47, 1][..],
        &[48, 49, 50, 51, 2][..],
    ];
    let outcomes = scripted(mode, x, z);
    let (count, script) = request_batch(mode, &outcomes);
    let rows = &rows[..count];
    work.input.hosted.push(TestTable::from_rows(&shape, rows));
    let mut file = File {
        context: &mut work.context,
        script,
        acquisitions: 0,
        batches: vec![],
    };
    let result =
        file_run::new(&mut work.worker, &mut work.input, &mut file).run(&work.plan, work.node);
    assert_eq!(file.acquisitions, usize::from(!rows.is_empty()));
    let issued = file.batches;
    let requests = requested(rows.len());
    let published = work.worker.table(work.node);
    match mode {
        Batch::Short | Batch::Long => {
            let (error, seen) = if matches!(mode, Batch::Short) {
                (OperatorFault::MissingInput, 1)
            } else {
                (OperatorFault::WrongBinding, 2)
            };
            assert_eq!(result, Err(error));
            assert_eq!(issued, [requested(seen)]);
            assert!(matches!(published, NodeTable::Absent));
        }
        Batch::Empty => {
            result?;
            assert!(
                matches!(published, NodeTable::Empty)
                    || matches!(&published,NodeTable::Materialized(table) if table.rows_as_words().is_empty())
            );
            crate::cases::check(SOURCE, "render_over_no_rows_asks_nothing", &vec![], &issued);
        }
        Batch::Unsupported => {
            assert_eq!(
                result,
                Err(OperatorFault::UnsupportedRender(Box::new(
                    crate::operator_catalog::errors::UnsupportedRenderFault {
                        context: "AttributeReceiver".to_owned().into(),
                        reason: 7.into()
                    }
                )))
            );
            assert!(matches!(published, NodeTable::Absent));
            crate::cases::check(
                SOURCE,
                "an_unsupported_rendering_refuses_the_batch_before_any_row",
                &vec![requests],
                &issued,
            );
        }
        Batch::Three => {
            result?;
            let NodeTable::Materialized(table) = published else {
                return Err(OperatorFault::NotRun);
            };
            assert_eq!(
                table.rows_as_words(),
                vec![
                    vec![40, 41, 42, 43, 0, u64::from(u32::from(x))],
                    vec![48, 49, 50, 51, 2, u64::from(u32::from(z))]
                ]
            );
            crate::cases::check(
                "crates/ryo/crates/operators/src/domain/render_batch/service_test.rs",
                "a_render_reads_its_node_in_its_context",
                &vec![requests.clone()],
                &issued,
            );
            crate::cases::check(
                SOURCE,
                "render_asks_once_with_each_node_s_role",
                &vec![requests],
                &issued,
            );
        }
    }
    Ok(())
}
#[test]
fn render_succeeds() -> Result<(), OperatorFault> {
    for batch in [Batch::Three, Batch::Empty, Batch::Unsupported] {
        observed(batch)?;
    }
    Ok(())
}

#[test]
fn render_rejects_incomplete_and_surplus_answers_without_publication() -> Result<(), OperatorFault>
{
    observed(Batch::Short)?;
    observed(Batch::Long)
}

/// At each failure the dictionary contains the preceding rendered words and the provider has seen no later request.
#[test]
fn render_preserves_provider_errors_and_stops_the_stream() -> Result<(), OperatorFault> {
    for size in [8_u32, 32] {
        let at = size / 2;
        for (script, message) in [
            (
                Script::RefuseAt {
                    at,
                    message: "unknown render context typo",
                },
                "unknown render context typo",
            ),
            (
                Script::RefuseAt {
                    at,
                    message: "no renderer for attribute-receiver",
                },
                "no renderer for attribute-receiver",
            ),
            (
                Script::RefuseAt {
                    at,
                    message: "provider could not render",
                },
                "provider could not render",
            ),
            (
                Script::UnsupportedAt(at),
                "unresolved render in AttributeReceiver: 7",
            ),
        ] {
            let shape = source_shape();
            let mut work = test_worker::restore(
                crate::builder::empty_tree(),
                crate::kernel_fixture::symbols(Off),
                &render_call(),
                [PlanInput::Hosted(0.into())],
                std::slice::from_ref(&shape),
                vec![],
                Off,
            )?;
            let data: Vec<_> = (0..size)
                .map(|node| [0, 0, 0, 0, u64::from(node)])
                .collect();
            let rows = data.iter().map(<[u64; 5]>::as_slice).collect::<Vec<_>>();
            work.input.hosted.push(TestTable::from_rows(&shape, &rows));
            let mut file = File {
                context: &mut work.context,
                script,
                acquisitions: 0,
                batches: Vec::new(),
            };
            let result = file_run::new(&mut work.worker, &mut work.input, &mut file)
                .run(&work.plan, work.node);
            assert_eq!(result.unwrap_err().to_string(), message);
            assert_eq!(file.acquisitions, 1);
            assert_eq!(file.batches, [requested(usize::try_from(at).unwrap() + 1)]);
            for node in 0..size {
                assert_eq!(
                    matches!(
                        file.context.find_word(node.to_string().as_bytes().into()),
                        TextLookup::Found(_)
                    ),
                    node < at && node % 3 != 0,
                    "node {node} of {size}: {message}"
                );
            }
            assert!(matches!(work.worker.table(work.node), NodeTable::Absent));
        }
    }
    Ok(())
}
