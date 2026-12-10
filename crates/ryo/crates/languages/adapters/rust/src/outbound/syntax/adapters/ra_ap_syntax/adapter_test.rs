//! The `ra_ap_syntax` adapter of the syntax port: runs the port's contract and holds the adapter's
//! trees against every `.rast` dump pinned under `tests/fixtures/standard/`.

use super::adapter::SyntaxRaApSyntaxAdapter;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::constants::OPAQUE_MACROS;
use crate::domain::syntax::service::{kind_name, kind_of};
use crate::outbound::syntax::fixtures::contract::check;
use crate::outbound::syntax::interface::Output;
use crate::outbound::syntax::interface::SyntaxPort as _;
use crate::outbound::syntax::types::{OpaqueMacros, SyntaxSource};
use ryo_language::{
    Builders as _, BuildersService, ByteSlice, ElementReads as _, ElementReadsService, Elements,
    ExpansionId, ExpansionMarks as _, ExpansionMarksService, KindBits, NameText, Offset, Position,
    PropertyId, ReportText, Symbols, TOKEN, TableBuilder,
};
use std::path::{Path, PathBuf};

/// Minimal `Output` adapter feeding directly into a `TableBuilder` for adapter tests.
struct TableOutput<'a, 'b> {
    /// Element table builder under test.
    elements: &'a mut TableBuilder<'b>,
}

impl Output for TableOutput<'_, '_> {
    fn string_values(&self) -> ryo_language::Flag {
        ryo_language::Flag::Raised
    }

    fn numeric_values(&self) -> ryo_language::Flag {
        ryo_language::Flag::Raised
    }

    fn enter(&mut self, kind: KindBits, start: Offset) {
        BuildersService.enter_node(self.elements, kind, start);
    }

    fn leave(&mut self, end: Offset) {
        BuildersService.leave_node(self.elements, end);
    }

    fn token(&mut self, kind: KindBits, start: Offset, end: Offset, decoded: Option<NameText<'_>>) {
        match decoded {
            Some(value) => BuildersService.decoded_token(self.elements, kind, start, end, value),
            None => BuildersService.token(self.elements, kind, start, end),
        }
    }

    fn token_decoded_with(
        &mut self,
        kind: KindBits,
        start: Offset,
        end: Offset,
        write: impl FnOnce(&mut crate::outbound::syntax::types::TapeTexts) -> ryo_language::Flag,
    ) {
        let mut scratch = crate::outbound::syntax::types::TapeTexts::default();
        let ok = write(&mut scratch);
        let decoded =
            (ok == ryo_language::Flag::Raised).then_some(NameText::from(scratch.0.as_str()));
        self.token(kind, start, end, decoded);
    }

    fn property(&mut self, key: PropertyId, value: NameText<'_>) {
        BuildersService.node_property(self.elements, key, value);
    }

    fn formatted(&mut self, key: PropertyId, value: std::fmt::Arguments<'_>) -> std::fmt::Result {
        BuildersService.node_property_fmt(self.elements, key, value)
    }

    fn diagnostic(&mut self, message: ReportText<'_>, start: Offset, end: Offset) {
        BuildersService.diagnose(self.elements, message, start, end);
    }

    fn adopt(&mut self, host: Position) {
        ExpansionMarksService.adopt(self.elements, host);
    }

    fn origin(&mut self, at: Position, host: Position, expansion: ExpansionId) {
        ExpansionMarksService.mark_expansion(self.elements, at, host, expansion);
    }

    fn release(&mut self) {
        ExpansionMarksService.release(self.elements);
    }
}

/// Scenarios exercised by the `ra_ap_syntax` adapter tests.
#[derive(Clone, Copy)]
enum Scenario {
    /// Runs the syntax port contract against `SyntaxRaApSyntaxAdapter`.
    Contract,
    /// Compares every pinned `.rast` tree under `tests/fixtures/standard/` against our walk.
    Pinned,
    /// Negative control: comparing a source against a different standard dump reports a difference.
    NegativeControl(&'static str, &'static str),
    /// A file starting with a UTF-8 BOM parses cleanly with zero diagnostics and preserved offsets.
    Utf8BomClean,
}

/// Adapter test cases following the crate's `CASES` table shape.
/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the_adapter_fulfils_the_syntax_port_contract"),
        word: Word::Succeeds,
        input: || Scenario::Contract,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("every_pinned_standard_tree_matches_our_walk"),
        word: Word::Succeeds,
        input: || Scenario::Pinned,
        expect: Expect::Value(""),
    },
    Case {
        name: CaseName("a_different_tree_is_a_difference"),
        word: Word::Succeeds,
        input: || Scenario::NegativeControl("fn alpha() {}", "SOURCE_FILE\n  FN\n"),
        expect: Expect::Value("difference"),
    },
    Case {
        name: CaseName("utf8_bom_parses_cleanly_as_leading_trivia"),
        word: Word::Succeeds,
        input: || Scenario::Utf8BomClean,
        expect: Expect::Value("clean_bom"),
    },
];

/// Walks `source` with `SyntaxRaApSyntaxAdapter` into `Elements`.
fn own_tree(source: &str) -> Elements {
    let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
    let adapter = SyntaxRaApSyntaxAdapter::new(OpaqueMacros(&OPAQUE_MACROS));
    {
        let mut builder = BuildersService.table_builder(
            &mut elements,
            &mut symbols,
            ByteSlice::from(source.as_bytes()),
        );
        let mut out = TableOutput {
            elements: &mut builder,
        };
        let result = adapter.read(SyntaxSource(source.as_bytes()), &mut out);
        assert_eq!(result, Ok(()));
    }
    elements
}

/// Formats `source`'s tree in rust-analyzer's `.rast` dump format.
fn printed(source: &str) -> String {
    let elements = own_tree(source);
    let mut levels: Vec<usize> = Vec::new();
    let mut out = String::new();
    for at in ElementReadsService.positions(&elements) {
        let parent = ElementReadsService.parent_at(&elements, at);
        let level = if parent == at {
            0
        } else {
            usize::try_from(u32::from(parent))
                .ok()
                .and_then(|place| levels.get(place))
                .map_or(0, |above| above + 1)
        };
        levels.push(level);
        let kind = kind_of(ElementReadsService.kind_at(&elements, at));
        let name = <&str>::from(kind_name(kind))
            .to_uppercase()
            .replace('-', "_");
        out.push_str(&"  ".repeat(level));
        out.push_str(&name);
        if u16::from(ElementReadsService.flags_at(&elements, at)) & u16::from(TOKEN) != 0 {
            let from = usize::try_from(u32::from(ElementReadsService.start_at(&elements, at)))
                .unwrap_or(0);
            let to =
                usize::try_from(u32::from(ElementReadsService.end_at(&elements, at))).unwrap_or(0);
            let slice = source.get(from..to).unwrap_or_default();
            let _written = std::fmt::Write::write_fmt(&mut out, format_args!(" {slice:?}"));
        }
        out.push('\n');
    }
    out
}

/// Returns the first differing line between our tree of `source` and the pinned `.rast` `dump`.
fn difference(source: &str, dump: &str) -> Option<String> {
    let ours = printed(source);
    let theirs: Vec<&str> = dump
        .lines()
        .take_while(|line| !line.starts_with("error "))
        .collect();
    let mine: Vec<&str> = ours.lines().collect();
    (0..mine.len().max(theirs.len())).find_map(|place| {
        let (have, standard) = (mine.get(place), theirs.get(place));
        (have != standard).then(|| {
            format!(
                "line {}: we have `{}`, the standard has `{}`",
                place + 1,
                have.copied().unwrap_or_default(),
                standard.copied().unwrap_or_default()
            )
        })
    })
}

/// Collects every `.rast` file beneath `dir` in sorted path order.
fn collect_rasts(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let entries = std::fs::read_dir(dir)?;
    let mut paths: Vec<PathBuf> = entries
        .collect::<std::io::Result<Vec<_>>>()?
        .into_iter()
        .map(|item| item.path())
        .collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_rasts(&path, out)?;
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rast") {
            out.push(path);
        } else {
            // Skip non-.rast files such as README.md or NOTICE.
        }
    }
    Ok(())
}

/// Resolves the matching `.rs` source path for a pinned `.rast` dump under `tests/fixtures/standard/`.
fn source_for_rast(fixtures_root: &Path, standard_root: &Path, rast: &Path) -> Option<PathBuf> {
    let rel = rast.strip_prefix(standard_root).ok()?;
    let rel_str = rel.to_str()?;
    let stem = rel_str.strip_suffix(".rast")?;
    if let Some(rest) = stem.strip_prefix("corpus/") {
        Some(fixtures_root.join("corpus").join(format!("{rest}.rs")))
    } else if let Some(rest) = stem.strip_prefix("suite/") {
        Some(fixtures_root.join("suite").join(format!("{rest}.rs")))
    } else {
        Some(fixtures_root.join("relations").join(stem).join("input.rs"))
    }
}

/// Runs all pinned `.rast` comparisons under `tests/fixtures/standard/`.
fn check_pinned_standard() -> String {
    let fixtures_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let standard_root = fixtures_root.join("standard");
    let mut rasts = Vec::new();
    if let Err(error) = collect_rasts(&standard_root, &mut rasts) {
        return format!(
            "unreadable standard dir {}: {error}",
            standard_root.display()
        );
    }
    assert!(
        !rasts.is_empty(),
        "tests/fixtures/standard must hold pinned .rast files"
    );
    let mut differences = Vec::new();
    for rast in rasts {
        let Some(source_path) = source_for_rast(&fixtures_root, &standard_root, &rast) else {
            differences.push(format!("unmapped: {}", rast.display()));
            continue;
        };
        let Ok(source) = std::fs::read_to_string(&source_path) else {
            differences.push(format!("unreadable source: {}", source_path.display()));
            continue;
        };
        let Ok(expected) = std::fs::read_to_string(&rast) else {
            differences.push(format!("unreadable dump: {}", rast.display()));
            continue;
        };
        if let Some(diff) = difference(&source, &expected) {
            differences.push(format!("mismatch: {}: {diff}", rast.display()));
        }
    }
    differences.join("; ")
}

/// Executes one adapter test scenario.
fn subject(scenario: Scenario) -> &'static str {
    match scenario {
        Scenario::Contract => {
            check(SyntaxRaApSyntaxAdapter::new);
            "ok"
        }
        Scenario::Pinned => {
            let diff = check_pinned_standard();
            Box::leak(diff.into_boxed_str())
        }
        Scenario::NegativeControl(source, pinned) => {
            if difference(source, pinned).is_some() {
                "difference"
            } else {
                "same"
            }
        }
        Scenario::Utf8BomClean => {
            let source = "\u{feff}fn main() {}";
            let elements = own_tree(source);
            let diags = usize::from(ElementReadsService.diagnostic_count(&elements));
            let first_token = Position::from(1_u32);
            let fn_start = ElementReadsService
                .positions(&elements)
                .find(|&pos| {
                    <&str>::from(kind_name(kind_of(
                        ElementReadsService.kind_at(&elements, pos),
                    ))) == "fn-kw"
                })
                .map(|pos| u32::from(ElementReadsService.start_at(&elements, pos)));
            let bom_span = (
                u32::from(ElementReadsService.start_at(&elements, first_token)),
                u32::from(ElementReadsService.end_at(&elements, first_token)),
            );
            if diags == 0 && bom_span == (0, 3) && fn_start == Some(3) {
                "clean_bom"
            } else {
                "broken_bom"
            }
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
