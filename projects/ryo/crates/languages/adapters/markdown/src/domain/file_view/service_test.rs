//! The `file_view` service's cases: decoded text storage, slice extraction, target resolution, and heading level reads.

use super::super::interface::{FileView as _, RecordDecoded as _};
use super::super::types::{Decodings, JoinedTarget, MarkdownSyntax, RowText};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::syntax::{interface::Syntax as _, service::kind_bits};
use crate::fixtures::contracts::view;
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
    /// Resolve a link with the custom site policy.
    SiteTarget(&'static str),
    /// Read decoded text supplied by the parser's selected token recorder.
    RecordedToken,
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
    Case {
        name: CaseName("bound_target_policy_keeps_site_links_external"),
        word: Word::Succeeds,
        input: || Scenario::SiteTarget("site/guide.md"),
        expect: Expect::Value(Cow::Borrowed("site/guide.md")),
    },
    Case {
        name: CaseName("bound_target_policy_joins_local_links"),
        word: Word::Succeeds,
        input: || Scenario::SiteTarget("guide.md"),
        expect: Expect::Value(Cow::Borrowed("docs/guide.md")),
    },
    Case {
        name: CaseName("parser_records_decoded_text_for_the_file_reader"),
        word: Word::Succeeds,
        input: || Scenario::RecordedToken,
        expect: Expect::Value(Cow::Borrowed("recorded-code")),
    },
];

/// Builds a synthetic heading tree and reads its written text and heading level.
fn check_heading_level() -> Value {
    let grammar = crate::SyntaxService::new(crate::fixtures::contract::QuietKit);
    let source = b"## hi\n";
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut decodings = Decodings::default();
    {
        let mut builder = writer(&mut tree, Count::from(64_usize));
        builder.enter_node(
            kind_bits(Kind::Node(Node::Root)),
            grammar.field_bits(Field::None),
            Offset::from(0_u32),
        );
        builder.enter_node(
            kind_bits(Kind::Node(Node::Heading)),
            grammar.field_bits(Field::Children),
            Offset::from(0_u32),
        );
        builder.token(
            kind_bits(Kind::Extra(Extra::Markup)),
            grammar.field_bits(Field::None),
            Offset::from(0_u32),
            Offset::from(3_u32),
        );
        view().record(
            &mut decodings,
            Offset::from(0_u32),
            Offset::from(3_u32),
            NameText::from("2"),
        );
        builder.token(
            kind_bits(Kind::Node(Node::Text)),
            grammar.field_bits(Field::Children),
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
    let text = <&str>::from(view().written(&syntax, heading));
    let level = view().level_of(&syntax, heading).map_or(0, |lvl| lvl.0);
    Cow::Owned(format!("{text}|{level}"))
}

/// Builds a synthetic inline-code tree and reads its recorded decoded text.
fn check_decoded_span() -> Value {
    let grammar = crate::SyntaxService::new(crate::fixtures::contract::QuietKit);
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut decodings = Decodings::default();
    {
        let mut builder = writer(&mut tree, Count::from(64_usize));
        builder.enter_node(
            kind_bits(Kind::Node(Node::Root)),
            grammar.field_bits(Field::None),
            Offset::from(0_u32),
        );
        builder.token(
            kind_bits(Kind::Node(Node::InlineCode)),
            grammar.field_bits(Field::Children),
            Offset::from(0_u32),
            Offset::from(5_u32),
        );
        view().record(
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
    let value = view().decoded(&syntax, code).map_or("", <&str>::from);
    Cow::Owned(value.to_owned())
}

/// Runs one `FileViewService` scenario.
fn subject(scenario: Input) -> Value {
    match scenario {
        Scenario::HeadingLevel => check_heading_level(),
        Scenario::DecodedSpan => check_decoded_span(),
        Scenario::RecordedToken => recorded_token(),
        Scenario::SiteTarget(written) => site_target(written),
        Scenario::RelativeTarget => {
            let mut out = RowText::default();
            let mut joined = JoinedTarget::default();
            let mut parts = Vec::new();
            view().resolve_target(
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

/// Keeps links to a generated site outside the repository.
struct SiteTargets;

impl ryo_language::Targets for SiteTargets {
    fn reach_of(&self, written: ryo_language::WrittenTarget<'_>) -> ryo_language::TargetReach {
        if <&str>::from(written.0).starts_with("site/") {
            ryo_language::TargetReach::Outside
        } else {
            ryo_language::TargetsService.reach_of(written)
        }
    }

    fn resolve_target(
        &self,
        located: SourcePath<'_>,
        written: ryo_language::WrittenTarget<'_>,
    ) -> ryo_language::ResolvedTarget {
        if self.reach_of(written) == ryo_language::TargetReach::Outside {
            ryo_language::ResolvedTarget::from(<&str>::from(written.0).to_owned())
        } else {
            ryo_language::TargetsService.resolve_target(located, written)
        }
    }
}

/// Resolve a destination with the selected policy before joining a relative path.
fn site_target(written: &str) -> Value {
    let reader = super::FileViewService::new(
        crate::fixtures::contract::QuietKit,
        ryo_language::CellsService,
        SiteTargets,
    );
    let mut out = RowText::default();
    let mut joined = JoinedTarget::default();
    let mut parts = Vec::new();
    reader.resolve_target(
        SourcePath::from("docs/a.md"),
        NameText::from(written),
        &mut out,
        &mut joined,
        &mut parts,
    );
    Cow::Owned(out.0)
}

/// Marks each decoded token to distinguish the selected recorder from the parser defaults.
struct MarkedTokens<R>(R);

impl<R: super::RecordDecoded> super::RecordDecoded for MarkedTokens<R> {
    fn record(&self, decodings: &mut Decodings, start: Offset, end: Offset, text: NameText<'_>) {
        let marked = format!("recorded-{}", <&str>::from(text));
        self.0
            .record(decodings, start, end, NameText::from(marked.as_str()));
    }
}

/// Parse inline code and read the marked token alongside the original source.
fn recorded_token() -> Value {
    use crate::fixtures::contract::QuietKit;
    use crate::outbound::syntax::interface::SyntaxOutboundPort as _;
    use crate::outbound::syntax::types::SyntaxSource;
    use ryo_language::TreeRead as _;

    let reader = view();
    let parser = crate::outbound::syntax::factory::pulldown_cmark(
        QuietKit,
        MarkedTokens(reader.clone()),
        ryo_language::SourceTextService::owned(QuietKit),
        crate::SyntaxService::new(QuietKit),
    );
    let source = b"` code `";
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut builder = writer(&mut tree, Count::from(64_usize));
    let mut decodings = Decodings::default();
    parser.read(
        SyntaxSource(source),
        &mut decodings,
        &mut crate::domain::file_view::types::WalkBuffers::default(),
        &mut builder,
    );
    let syntax = MarkdownSyntax {
        table: finished(&mut builder),
        text: ByteSlice::from(&source[..]),
        file: FileId::from(0_u32),
        path: SourcePath::from("a.md"),
        decodings: &decodings,
    };
    let code = syntax
        .table
        .ids_of_kind(kind_bits(Kind::Node(Node::InlineCode)));
    let [at] = code else {
        panic!("expected exactly one inline code node");
    };
    assert_eq!(reader.written(&syntax, *at), NameText::from("` code `"));
    let decoded = reader.decoded(&syntax, *at).map_or("", <&str>::from);
    Cow::Owned(decoded.to_owned())
}
