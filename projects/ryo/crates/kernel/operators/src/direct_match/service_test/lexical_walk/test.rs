//! Task 3 proofs: explicit `LexicalFileServicePort` (`TreeConsumerServicePort::LexicalWalk`)
//! on rejected source files with zero AST walk and zero fake AST nodes.

#![cfg(test)]

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::FileContext;
use super::super::harness::fixtures::{self as harness, QuietKit};
use ryo_language::ProviderCapabilities;
use ryo_language::connection::concepts::vocabulary::constants::EMPTY_WALK_VOCABULARY;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::schema::{
    EMPTY_KIND_MASK, MaskAvailability, SyntaxToken, SyntaxTokenList, TokenKindMasks,
    TokenSelection, TokenSignificance,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::ProviderIdentity;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EmissionPolicy, LineSpatialFilter, MatchClause, MatchCondition,
    MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, StructuralFactValue,
    StructuralMatch, StructuralTest,
};
use ryo_plan::pattern_plan::types::{EdgeKey, EdgePath, Navigation, Seal, StructuralEdge};
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;
use std::cell::Cell;

struct RejectedLexicalView<'a> {
    tokens: &'a [SyntaxToken],
    comments: &'a [RawComment],
    token_fact_value: &'a str,
    token_fact_calls: &'a Cell<usize>,
    comment_calls: &'a Cell<usize>,
    masks: TokenKindMasks,
}

impl LexicalFileServicePort for RejectedLexicalView<'_> {
    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        match selection {
            TokenSelection::All => out.0.extend_from_slice(self.tokens),
            TokenSelection::SignificantOnly => {
                for &tok in self.tokens {
                    if tok.significance == TokenSignificance::Significant {
                        out.0.push(tok);
                    }
                }
            }
            TokenSelection::Only(mask) => {
                for &tok in self.tokens {
                    if mask[tok.kind] == Flag::Raised {
                        out.0.push(tok);
                    }
                }
            }
        }
    }

    fn token_fact(
        &self,
        _token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        self.token_fact_calls.set(self.token_fact_calls.get() + 1);
        if property == SyntaxProperty::StringDecoded {
            Ok(SyntaxValue::Text(self.token_fact_value.into()))
        } else {
            Ok(SyntaxValue::Absent)
        }
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        self.masks
    }

    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.masks.present[kind]
    }

    fn comments(&self) -> &[RawComment] {
        self.comment_calls.set(self.comment_calls.get() + 1);
        self.comments
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }
}

struct LexicalOnlyProvider {
    tokens: Vec<SyntaxToken>,
    comments: Vec<RawComment>,
    diagnostics: Vec<ByteSpan>,
    token_fact_value: String,
    token_fact_calls: Cell<usize>,
    comment_calls: Cell<usize>,
}

struct LexicalOnlySession<'a, C>(&'a LexicalOnlyProvider, &'a mut C);

impl<'a, C> From<(&'a LexicalOnlyProvider, TreeSessionContext<'a, C, ()>)>
    for LexicalOnlySession<'a, C>
{
    fn from(
        (
            provider,
            TreeSessionContext {
                consumer,
                storage: _,
            },
        ): (&'a LexicalOnlyProvider, TreeSessionContext<'a, C, ()>),
    ) -> Self {
        Self(provider, consumer)
    }
}

impl<C> SyntaxTreeSessionServicePort for LexicalOnlySession<'_, C>
where
    C: TreeConsumerServicePort,
{
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let mut present = EMPTY_KIND_MASK;
        for &tok in &self.0.tokens {
            present.extend([tok.kind]);
        }
        let view = RejectedLexicalView {
            tokens: &self.0.tokens,
            comments: &self.0.comments,
            token_fact_value: &self.0.token_fact_value,
            token_fact_calls: &self.0.token_fact_calls,
            comment_calls: &self.0.comment_calls,
            masks: TokenKindMasks { availability: MaskAvailability::Supported, present: present, adjacent: EMPTY_KIND_MASK },
        };
        for &diag in &self.0.diagnostics {
            self.1.syntax_diagnostic(diag);
        }
        // Opens ONLY `C::LexicalWalk` (NEVER `C::Walk` — zero AST nodes constructed!).
        C::LexicalWalk::from((&mut *self.1, &view)).run()?;
        Ok(SyntaxAcceptance::Rejected)
    }
}

impl SyntaxTreeProviderServicePort for LexicalOnlyProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = LexicalOnlySession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(String::from("lexical-only-rejected-provider"))
    }

    fn grammar(&self) -> WalkVocabulary {
        EMPTY_WALK_VOCABULARY
    }

    fn capabilities(&self) -> ProviderCapabilities {
        harness::test_caps()
    }
}

fn build_lexical_walk_plans() -> [MatchPlan; 4] {
    let file_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::File,
                kinds: Vec::new(),
                tests: vec![StructuralTest::Capture(WordText::from("^()".to_owned()))],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::File),
                comparison: Comparison::Equal,
                right: MatchValue::Bytes(WordText::from("broken.py".to_owned())),
            }],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let line_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Line,
                kinds: Vec::new(),
                tests: vec![StructuralTest::Matches(WordText::from("TODO".to_owned()))],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Comments {
                rules: Box::new([WordText::from("r_line".to_owned())]),
                directive: WordText::from(r"^\s*(?P<same>ignore)(?:\s+(?P<list>.*?))?$".to_owned()),
                entry: WordText::from("(?P<name>[a-z_]+)".to_owned()),
            },
        },
        alternatives: Vec::new(),
    };
    let token_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(2)],
                tests: vec![StructuralTest::Fact {
                    property: SyntaxProperty::StringDecoded,
                    comparison: Comparison::Equal,
                    value: StructuralFactValue::Bytes(WordText::from("secret_tok".to_owned())),
                }],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let ast_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    [file_plan, line_plan, token_plan, ast_plan]
}

#[test]
fn explicit_lexical_walk_runs_file_line_comment_and_token_clauses_without_ast() {
    let compiler = compiler::factory::new(QuietKit);
    let plans = build_lexical_walk_plans();
    let prog = compiler
        .compile_with_capabilities(&[], harness::test_caps(), &plans)
        .expect("compile lexical walk pack");

    let source = b"TODO skip # ignore r_line\nTODO keep 'secret\\x5ftok'\n";
    let provider = LexicalOnlyProvider {
        tokens: vec![SyntaxToken {
            kind: KindBits(2),
            field: FieldCode(0),
            span: harness::span(36, 51),
            significance: TokenSignificance::Significant,
        }],
        comments: vec![RawComment {
            span: harness::span(10, 25),
            body: harness::span(11, 25),
        }],
        diagnostics: vec![harness::span(0, 4)],
        token_fact_value: String::from("secret_tok"),
        token_fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };

    let mut exec = harness::make_exec(&provider);
    let outcome = exec
        .execute(
            &prog,
            FileContext::from("broken.py"),
            ByteSlice::from(source.as_slice()),
        )
        .expect("LexicalWalk execution succeeds cleanly");

    assert_eq!(outcome.acceptance, SyntaxAcceptance::Rejected);
    assert_eq!(outcome.diagnostics, vec![harness::span(0, 4)]);
    let got: Vec<(usize, u32, u32)> = outcome
        .hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(
        got,
        vec![(0, 0, 0), (1, 26, 51), (2, 36, 51)],
        "expected file hit (0), uncommented line hit (1), flat token hit (2), and ZERO AST hits (3)"
    );
    assert_eq!(provider.token_fact_calls.get(), 1);
    assert_eq!(provider.comment_calls.get(), 1);
}

fn build_chained_lexical_plan() -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::File,
                kinds: Vec::new(),
                tests: Vec::new(),
                edges: vec![
                    StructuralEdge {
                        navigation: Navigation::Descendant,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Token,
                            kinds: vec![KindBits(3)],
                            tests: vec![StructuralTest::Capture(WordText::from(
                                "tag: ([A-Z]+)".to_owned(),
                            ))],
                            edges: Vec::new(),
                            capture: CaptureMode::Project,
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Descendant,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Token,
                            kinds: vec![KindBits(2)],
                            tests: vec![StructuralTest::Line(Count(1))],
                            edges: Vec::new(),
                            capture: CaptureMode::Local,
                        },
                    },
                ],
                capture: CaptureMode::Local,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

#[test]
fn explicit_lexical_walk_executes_chained_descendant_token_groups_on_rejected_file() {
    let plan = build_chained_lexical_plan();

    let compiler = compiler::factory::new(QuietKit);
    let prog = compiler
        .compile_with_capabilities(&[], harness::test_caps(), &[plan])
        .expect("compile chained lexical token clause");

    let source = b"bad(  # tag: FOO\n";
    let provider = LexicalOnlyProvider {
        tokens: vec![
            SyntaxToken {
                kind: KindBits(2),
                field: FieldCode(0),
                span: harness::span(0, 3),
                significance: TokenSignificance::Significant,
            },
            SyntaxToken {
                kind: KindBits(3),
                field: FieldCode(0),
                span: harness::span(6, 16),
                significance: TokenSignificance::Trivia,
            },
        ],
        comments: Vec::new(),
        diagnostics: vec![harness::span(3, 4)],
        token_fact_value: String::new(),
        token_fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };

    let mut exec = harness::make_exec(&provider);
    let outcome = exec
        .execute(
            &prog,
            FileContext::from("broken.py"),
            ByteSlice::from(source.as_slice()),
        )
        .expect("chained Descendant(Token) LexicalWalk must succeed");

    assert_eq!(outcome.acceptance, SyntaxAcceptance::Rejected);
    let got: Vec<(usize, u32, u32)> = outcome
        .hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(got, vec![(0, 13, 16)]);
}
