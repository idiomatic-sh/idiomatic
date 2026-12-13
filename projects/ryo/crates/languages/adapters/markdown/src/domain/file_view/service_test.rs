//! The `file_view` service's cases: decoded text storage, slice extraction, target resolution, and heading level reads.

use super::super::interface::FileView as _;
use super::super::types::{Decodings, JoinedTarget, MarkdownSyntax, RowText};
use super::FileViewService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{field_bits, kind_bits};
use crate::domain::syntax::types::{Field, Kind};
use ryo_language::{
    ByteSlice, Count, FileId, FileTree, NameText, Offset, Position, SourcePath, TreeWrite as _,
    finished, writer,
};
use std::borrow::Cow;

/// Scenario exercising `FileViewService`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Extracts written text and heading level from a minimal synthetic tree.
    HeadingLevel,
    /// Records and retrieves decoded token text by span.
    DecodedSpan,
    /// Resolves a relative parent link with fragment without allocating after warmup.
    RelativeTarget,
}

/// Scenario input.
type Input = Scenario;
/// Rendered answer string.
type Value = Cow<'static, str>;
/// Infallible unit error type.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("reads_written_text_and_heading_level"),
        word: Word::Succeeds,
        input: || Scenario::HeadingLevel,
        expect: Expect::Value(Cow::Borrowed("## hi\n|2")),
    },
    Case {
        name: CaseName("records_and_reads_decoded_token_text"),
        word: Word::Succeeds,
        input: || Scenario::DecodedSpan,
        expect: Expect::Value(Cow::Borrowed("decoded-code")),
    },
    Case {
        name: CaseName("resolves_relative_link_with_parent_segment"),
        word: Word::Succeeds,
        input: || Scenario::RelativeTarget,
        expect: Expect::Value(Cow::Borrowed("guide.md#setup")),
    },
];

/// Builds a synthetic heading tree and reads its written text and heading level.
fn check_heading_level() -> Value {
    let source = b"## hi\n";
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut decodings = Decodings::default();
    {
        let mut builder = writer(&mut tree, Count::from(64_usize));
        builder.enter_node(
            kind_bits(Kind::Node(Node::Root)),
            field_bits(Field::None),
            Offset::from(0_u32),
        );
        builder.enter_node(
            kind_bits(Kind::Node(Node::Heading)),
            field_bits(Field::Children),
            Offset::from(0_u32),
        );
        builder.token(
            kind_bits(Kind::Extra(Extra::Markup)),
            field_bits(Field::None),
            Offset::from(0_u32),
            Offset::from(3_u32),
        );
        FileViewService.record(
            &mut decodings,
            Offset::from(0_u32),
            Offset::from(3_u32),
            NameText::from("2"),
        );
        builder.token(
            kind_bits(Kind::Node(Node::Text)),
            field_bits(Field::Children),
            Offset::from(3_u32),
            Offset::from(5_u32),
        );
        builder.leave_node(Offset::from(6_u32));
        builder.leave_node(Offset::from(6_u32));
        let _: &FileTree<crate::fixtures::contract::QuietKit> = finished(&mut builder);
    }
    let syntax = MarkdownSyntax {
        table: &tree,
        text: ByteSlice::from(&source[..]),
        file: FileId::from(0_u32),
        path: SourcePath::from("a.md"),
        decodings: &decodings,
    };
    let heading = Position::from(1_u32);
    let text = <&str>::from(FileViewService.written(&syntax, heading));
    let level = FileViewService
        .level_of(&syntax, heading)
        .map_or(0, |lvl| lvl.0);
    Cow::Owned(format!("{text}|{level}"))
}

/// Builds a synthetic inline-code tree and reads its recorded decoded text.
fn check_decoded_span() -> Value {
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut decodings = Decodings::default();
    {
        let mut builder = writer(&mut tree, Count::from(64_usize));
        builder.enter_node(
            kind_bits(Kind::Node(Node::Root)),
            field_bits(Field::None),
            Offset::from(0_u32),
        );
        builder.token(
            kind_bits(Kind::Node(Node::InlineCode)),
            field_bits(Field::Children),
            Offset::from(0_u32),
            Offset::from(5_u32),
        );
        FileViewService.record(
            &mut decodings,
            Offset::from(0_u32),
            Offset::from(5_u32),
            NameText::from("decoded-code"),
        );
        builder.leave_node(Offset::from(5_u32));
        let _: &FileTree<crate::fixtures::contract::QuietKit> = finished(&mut builder);
    }
    let syntax = MarkdownSyntax {
        table: &tree,
        text: ByteSlice::from(&b"`abc`"[..]),
        file: FileId::from(0_u32),
        path: SourcePath::from("a.md"),
        decodings: &decodings,
    };
    let code = Position::from(1_u32);
    let value = FileViewService
        .decoded(&syntax, code)
        .map_or("", <&str>::from);
    Cow::Owned(value.to_owned())
}

/// Runs one `FileViewService` scenario.
fn subject(scenario: Input) -> Value {
    match scenario {
        Scenario::HeadingLevel => check_heading_level(),
        Scenario::DecodedSpan => check_decoded_span(),
        Scenario::RelativeTarget => {
            let mut out = RowText::default();
            let mut joined = JoinedTarget::default();
            let mut parts = Vec::new();
            FileViewService.resolve_target(
                SourcePath::from("docs/a.md"),
                NameText::from("../guide.md#setup"),
                &mut out,
                &mut joined,
                &mut parts,
            );
            Cow::Owned(out.0)
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |scenario| Ok(subject(scenario)));
}
