//! The factory binds a worker that can refuse a file before lending its tree.
use super::interface::SyntaxTreeFactoryServicePort;
use crate::walk::concepts::{
    syntax_tree::{
        interface::SyntaxTreeServicePort,
        schema::{NodeLookup, TokenLookup, TreeWork},
    },
    syntax_tree_provider::interface::{
        SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
    },
    tree_consumer::interface::{TreeConsumerServicePort, TreeWalkServicePort},
};
use crate::{Count, NameText, TokenDemand, connection::errors::WalkError};

struct Factory;
struct Parser;
struct Session<'a>(&'a mut usize);
struct Observer(usize);
struct Inspect<'a, T>(&'a mut Observer, &'a T);
impl SyntaxTreeFactoryServicePort for Factory {
    fn syntax_tree(&self) -> impl SyntaxTreeProviderServicePort {
        Parser
    }
}
impl SyntaxTreeProviderServicePort for Parser {
    type Storage = usize;
    fn storage(&self) -> usize {
        0
    }
    type Session<'a, C: TreeConsumerServicePort + 'a> = Session<'a>;
}
impl<'a, C> From<(&'a Parser, &'a mut C, &'a mut usize)> for Session<'a> {
    fn from((_, _, files): (&'a Parser, &'a mut C, &'a mut usize)) -> Self {
        Self(files)
    }
}
impl SyntaxTreeSessionServicePort for Session<'_> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        source: &[u8],
        _tokens: TokenDemand,
    ) -> Result<(), WalkError> {
        *self.0 += 1;
        let _text = str::from_utf8(source).map_err(|_error| WalkError::Rejected)?;
        Err(WalkError::Unsupported)
    }
}
impl TreeConsumerServicePort for Observer {
    fn begin_file(&mut self) {
        self.0 = 0;
    }
    type Walk<'a, T: SyntaxTreeServicePort + 'a> = Inspect<'a, T>;
}
impl<'a, T> From<(&'a mut Observer, &'a T)> for Inspect<'a, T> {
    fn from((observer, tree): (&'a mut Observer, &'a T)) -> Self {
        Self(observer, tree)
    }
}
impl<T: SyntaxTreeServicePort> TreeWalkServicePort for Inspect<'_, T> {
    fn walk(&mut self) -> Result<(), WalkError> {
        assert_eq!(self.1.analysis_state(), TreeWork::default());
        let root = self.1.root();
        assert!(self.1.parent(root) == NodeLookup::Missing);
        let TokenLookup::Found(token) = self.1.token(root, Count(0)) else {
            return Err(WalkError::Rejected);
        };
        assert_eq!(token.span.start, self.1.span(root).start);
        self.0.0 += 1;
        Ok(())
    }
}
fn refusals<P>(parser: &P)
where
    P: SyntaxTreeProviderServicePort,
{
    let mut files = parser.storage();
    let mut observer = Observer(1);
    observer.begin_file();
    {
        let mut session = P::Session::from((parser, &mut observer, &mut files));
        assert_eq!(
            session.open_tree("one".into(), &[0xff], TokenDemand::WithTokens),
            Err(WalkError::Rejected)
        );
        assert_eq!(
            session.open_tree("two".into(), b"valid", TokenDemand::WithTokens),
            Err(WalkError::Unsupported)
        );
    }
    assert_eq!(observer.0, 0);
}
#[test]
fn factory_sessions_preserve_refusals() {
    let parser = Factory.syntax_tree();
    refusals(&parser);
}
