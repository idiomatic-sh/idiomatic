//! A one-production grammar for testing direct execution with borrowed file input.
use instrumentation::Off;
use ryo_language::ByteSpan;
use ryo_language::NameText;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::ScopedAnnotation;
use ryo_language::walk::concepts::syntax_stream::schema::{CommentDemand, FileFacts, RawComment};
use ryo_language::walk::concepts::syntax_stream::schema::{
    Disposition, SuppressionRequest, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_visit::schema::SiblingSignificance;
use ryo_language::walk::concepts::{
    syntax_session::interface::SyntaxSessionServicePort,
    syntax_stream::interface::SyntaxStreamServicePort,
    syntax_visit::{interface::SyntaxVisitServicePort, schema::SyntaxNode},
};
use ryo_language::{SuppressionKind, SyntaxProperty};
use ryo_language::{
    SyntaxAcceptance, TokenDemand,
    author::types::ByteSlice,
    connection::{concepts::vocabulary::types::WalkVocabulary, errors::WalkError},
};
use ryo_plan::pattern_plan::{
    self,
    interface::PatternPlanServicePort as _,
    types::{MatchPlan, PatternFault},
};
use ryo_relations::description::types::{KindVocabulary, KindWord, LanguageName};
use ryo_ryoql::pattern::types::PatternLibrary;
use ryo_ryoql::{pattern, query_tokens};

/// Resolve the captured rule before measurement.
pub(crate) fn plan(text: &str) -> Result<MatchPlan, PatternFault> {
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("unit")),
        kinds: vec![KindWord::from(String::from("root"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    pattern_plan::factory::new(
        pattern::factory::new(
            query_tokens::factory::new(Off),
            PatternLibrary::default(),
            Off,
        ),
        Off,
    )
    .lower(text.into(), &vocabulary, 1_usize.into())
}

/// Root of a single source.
pub(crate) fn root() -> SyntaxNode {
    SyntaxNode {
        id: 0,
        kind: 0,
        tag: 0,
        field: 0,
        ordinal: 0,
        significance: SiblingSignificance::Significant,
        significant: 0,
        start: 0,
    }
}

/// Structural projections require neither contextual facts nor comments.
pub(crate) fn require_no_requests(sink: &mut impl SyntaxVisitServicePort) -> Result<(), WalkError> {
    let mut requests = Vec::new();
    if sink.requests(&mut requests)? != CommentDemand::Dormant || !requests.is_empty() {
        return Err(WalkError::Library);
    }
    Ok(())
}

/// Reader of one complete root.
pub(crate) struct Document;
/// Scoped visitor binding.
pub(crate) struct Visit<'a, S>(&'a mut S);
impl<'a, S> From<(&'a Document, &'a mut S, &'a mut ())> for Visit<'a, S> {
    fn from((_, sink, ()): (&'a Document, &'a mut S, &'a mut ())) -> Self {
        Self(sink)
    }
}
impl SyntaxStreamServicePort for Document {
    type Storage = ();
    type Session<'a, S: SyntaxVisitServicePort + 'a> = Visit<'a, S>;
    const BINDING_BYTES: &'static [u8] = &[];

    fn expression_prefix<'a>(&self, source: ByteSlice<'a>) -> impl Iterator<Item = u8> + 'a {
        <&[u8]>::from(source).iter().copied()
    }
    fn fact(
        &self,
        _storage: &mut Self::Storage,
        _file: NameText<'_>,
        source: ByteSlice<'_>,
        property: SyntaxProperty,
    ) -> SyntaxValue {
        assert_eq!(
            property,
            SyntaxProperty::StringDecoded,
            "unexpected fixture property"
        );
        String::from_utf8(<&[u8]>::from(source).to_vec())
            .map_or(SyntaxValue::Absent, SyntaxValue::Text)
    }
    fn contextual(&self) -> &'static [SyntaxProperty] {
        &[]
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::default()
    }
}
impl<S: SyntaxVisitServicePort> SyntaxSessionServicePort for Visit<'_, S> {
    fn visit(
        &mut self,
        _file: NameText<'_>,
        source: ByteSlice<'_>,
        demand: TokenDemand,
        facts: &mut FileFacts,
    ) -> Result<SyntaxAcceptance, WalkError> {
        if demand != TokenDemand::NodesOnly {
            return Err(WalkError::WorkerMismatch);
        }
        self.0.enter(root());
        let bytes = <&[u8]>::from(source);
        let end = u32::try_from(bytes.len()).map_err(|_err| WalkError::Library)?;
        self.0.leave(end);
        if self.0.requests(&mut facts.requests)? == CommentDemand::Requested
            && let Some(index) = bytes.iter().position(|byte| *byte == b'#')
        {
            let start = u32::try_from(index).map_err(|_err| WalkError::Library)?;
            facts.comments.push(RawComment {
                span: ByteSpan {
                    start: start.into(),
                    end: end.into(),
                },
                body: ByteSpan {
                    start: (start + 1).into(),
                    end: end.into(),
                },
            });
        }
        Ok(SyntaxAcceptance::Accepted)
    }
}
/// Require coverage of the entire input.
pub(crate) struct Whole;
impl PolicyServicePort for Whole {
    type Facts = usize;
    fn prepare(&self, source: ByteSlice<'_>, _annotations: &[ScopedAnnotation], facts: &mut usize) {
        *facts = <&[u8]>::from(source).len();
    }
    fn decide(&self, facts: &usize, request: SuppressionRequest<'_>) -> Disposition {
        if request.kind == SuppressionKind::Attributes
            && <&str>::from(request.argument) == "whole"
            && u32::from(request.span.start) == 0
            && usize::try_from(u32::from(request.span.end)) == Ok(*facts)
        {
            Disposition::Publish
        } else {
            Disposition::Suppress
        }
    }
}
