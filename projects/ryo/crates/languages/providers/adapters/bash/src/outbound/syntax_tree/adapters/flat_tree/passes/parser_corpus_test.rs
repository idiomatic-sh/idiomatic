//! Version enforcement, capability consistency, and full ShellCheck corpus parse tests.

use super::super::factory;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::node::factory as node_factory;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::{Settings, Version};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeList, SyntaxTokenList, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, NameText, SyntaxAcceptance, SyntaxProperty};
use std::fs;
use std::path::Path;
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

struct FactAuditConsumer {
    token_fact_checks: Vec<(SyntaxProperty, Result<SyntaxValue, WalkError>)>,
    const_key_err: Option<WalkError>,
}

struct FactAuditWalk<'a, T>(&'a mut FactAuditConsumer, &'a T);

impl<'a, T> From<(&'a mut FactAuditConsumer, &'a T)> for FactAuditWalk<'a, T> {
    fn from((consumer, tree): (&'a mut FactAuditConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for FactAuditConsumer {
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = FactAuditWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for FactAuditWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let root = self.1.root();
        self.0.const_key_err = self.1.fact(root, SyntaxProperty::ConstantKey).err();
        let mut first_leaf_tok = None;
        let mut stack = vec![root];
        let mut children = NodeList(Vec::new());
        while let Some(cur) = stack.pop() {
            let mut toks = SyntaxTokenList(Vec::new());
            self.1
                .tokens(cur, TokenSelection::SignificantOnly, &mut toks);
            if let Some(&tok) = toks.0.first()
                && self.1.node(cur).span == tok.span
            {
                first_leaf_tok = Some((cur, tok));
                break;
            }
            children.0.clear();
            self.1.children(cur, &mut children);
            for &child in children.0.iter().rev() {
                stack.push(child);
            }
        }
        if let Some((owner, tok)) = first_leaf_tok {
            for prop in [
                SyntaxProperty::StaticName,
                SyntaxProperty::ConstantKey,
                SyntaxProperty::BindingReads,
                SyntaxProperty::ExpressionKey,
                SyntaxProperty::ScopeId,
            ] {
                let res = self.1.token_fact(owner, tok, prop);
                self.0.token_fact_checks.push((prop, res));
            }
        }
        Ok(())
    }
}

fn parse_with_version(
    version: Version,
    src: &str,
) -> Result<(SyntaxAcceptance, FactAuditConsumer), WalkError> {
    let adapter = factory::new(
        Settings::new(version),
        QuietKit,
        node_factory::new(QuietKit),
    );
    let mut storage = adapter.storage();
    let mut consumer = FactAuditConsumer {
        token_fact_checks: Vec::new(),
        const_key_err: None,
    };
    let status = open_session(&adapter, &mut consumer, &mut storage)
        .open_tree(NameText::from("audit.sh"), ByteSlice::from(src.as_bytes()))?;
    Ok((status, consumer))
}

fn open_session<'a, P, C>(
    adapter: &'a P,
    consumer: &'a mut C,
    storage: &'a mut P::Storage,
) -> P::Session<'a, C>
where
    P: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort + 'a,
{
    P::Session::from((adapter, TreeSessionContext { consumer, storage }))
}

fn run_np26_and_np27() -> Result<&'static str, WalkError> {
    for (ver, expected_id) in [
        (Version::Bash3, "bash:flat_tree:version=Bash3"),
        (Version::Bash4, "bash:flat_tree:version=Bash4"),
        (Version::Bash5, "bash:flat_tree:version=Bash5"),
    ] {
        let adapter = factory::new(
            Settings::new(ver),
            QuietKit,
            node_factory::new(QuietKit),
        );
        let id = adapter.provider_identity();
        assert_eq!(id.0, expected_id);
        assert!(!id.0.contains("ts_tree"));
    }

    let bash4_features = [
        "echo a |& cat\n",
        "echo a &>>out\n",
        "case x in a) echo 1 ;& b) echo 2 ;;& esac\n",
        "echo \"${x^^}\"\n",
        "echo \"${x@Q}\"\n",
    ];
    for src in bash4_features {
        let (v3, _) = parse_with_version(Version::Bash3, src)?;
        let (v4, _) = parse_with_version(Version::Bash4, src)?;
        let (v5, _) = parse_with_version(Version::Bash5, src)?;
        assert_eq!(v3, SyntaxAcceptance::Rejected, "Bash3 must reject {src:?}");
        assert_eq!(v4, SyntaxAcceptance::Accepted, "Bash4 must accept {src:?}");
        assert_eq!(v5, SyntaxAcceptance::Accepted, "Bash5 must accept {src:?}");
    }

    let bash5_features = [
        "echo \"${x@U}\"\n",
        "echo \"${x@L}\"\n",
        "echo \"${x@K}\"\n",
    ];
    for src in bash5_features {
        let (v3, _) = parse_with_version(Version::Bash3, src)?;
        let (v4, _) = parse_with_version(Version::Bash4, src)?;
        let (v5, _) = parse_with_version(Version::Bash5, src)?;
        assert_eq!(v3, SyntaxAcceptance::Rejected, "Bash3 must reject {src:?}");
        assert_eq!(v4, SyntaxAcceptance::Rejected, "Bash4 must reject {src:?}");
        assert_eq!(v5, SyntaxAcceptance::Accepted, "Bash5 must accept {src:?}");
    }
    Ok("np26_27_ok")
}

fn run_f10_capabilities() -> Result<&'static str, WalkError> {
    let adapter = factory::new(
        Settings::latest(),
        QuietKit,
        node_factory::new(QuietKit),
    );
    let caps = adapter.capabilities();
    assert_eq!(
        caps.supported_properties - SyntaxProperty::ConstantKey,
        caps.supported_properties
    );
    for prop in [
        SyntaxProperty::ConstantKey,
        SyntaxProperty::BindingReads,
        SyntaxProperty::ExpressionKey,
        SyntaxProperty::ScopeId,
    ] {
        assert_eq!(caps.token_properties - prop, caps.token_properties);
    }
    assert_eq!(
        caps.token_properties | SyntaxProperty::StaticName,
        caps.token_properties
    );

    let (status, snap) = parse_with_version(Version::Bash5, "echo hi\n")?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert_eq!(snap.const_key_err, Some(WalkError::Unsupported));
    assert_ne!(snap.token_fact_checks.len(), 0_usize);
    for (prop, res) in &snap.token_fact_checks {
        if *prop == SyntaxProperty::StaticName {
            assert_eq!(*res, Ok(SyntaxValue::Text("echo".into())));
        } else {
            assert_eq!(*res, Err(WalkError::Unsupported), "{prop:?}");
        }
    }
    Ok("f10_ok")
}

/// Unescape a single-line TOML basic string literal from `cases.toml`.
fn unescape_toml_basic(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('"') => out.push('"'),
            Some('\\') | None => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
        }
    }
    out
}

fn run_shellcheck_corpus() -> Result<&'static str, WalkError> {
    let rules_dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("benchmarks/linters/shellcheck/rules");
    let entries = fs::read_dir(&rules_dir).expect("read shellcheck rules dir");
    let (mut rule_count, mut case_count) = (0_usize, 0_usize);
    for entry in entries {
        let cases_path = entry.expect("dir entry").path().join("cases.toml");
        if !cases_path.is_file() {
            continue;
        }
        rule_count = rule_count.saturating_add(1_usize);
        let content = fs::read_to_string(&cases_path).expect("read cases.toml");
        for line in content.lines() {
            let Some((_, rest)) = line.split_once(".sh\" = \"") else {
                continue;
            };
            let Some(raw_src) = rest.strip_suffix("\" }") else {
                continue;
            };
            let script = unescape_toml_basic(raw_src);
            let (status, _) = parse_with_version(Version::Bash5, &script)?;
            assert_eq!(
                status,
                SyntaxAcceptance::Accepted,
                "{cases_path:?}: {script:?}"
            );
            case_count = case_count.saturating_add(1_usize);
        }
    }
    assert_eq!(rule_count, 132_usize, "expected all 132 ShellCheck rules");
    assert!(
        case_count >= 400_usize,
        "expected >= 400 cases, got {case_count}"
    );
    Ok("corpus_ok")
}

type Input = fn() -> Result<&'static str, WalkError>;
type Value = &'static str;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("np26_and_np27_provider_identity_and_bash_version_enforcement"),
        word: Word::Succeeds,
        input: || run_np26_and_np27,
        expect: Expect::Value("np26_27_ok"),
    },
    Case {
        name: CaseName("f10_capabilities_match_runtime_fact_and_token_fact"),
        word: Word::Succeeds,
        input: || run_f10_capabilities,
        expect: Expect::Value("f10_ok"),
    },
    Case {
        name: CaseName("shellcheck_corpus_all_132_rules_parse_and_validate_cleanly"),
        word: Word::Succeeds,
        input: || run_shellcheck_corpus,
        expect: Expect::Value("corpus_ok"),
    },
];

fn subject(run: Input) -> Result<Value, Failure> {
    run()
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
