//! Admission and live grammar contracts for the syntax tree port.
use super::super::interface::SyntaxTreeOutboundPort;
use ryo_language::walk::concepts::{
    syntax_stream::schema::SyntaxValue,
    syntax_tree::{
        interface::SyntaxTreeServicePort,
        schema::{NodeLookup, TokenLookup, TreeWork},
    },
    syntax_tree_provider::interface::{
        SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
    },
    tree_consumer::interface::{TreeConsumerServicePort, TreeWalkServicePort},
};
use ryo_language::{Count, SyntaxProperty, TokenDemand, connection::errors::WalkError};

const FILES: [(&str, &[u8], TokenDemand); 2] = [
    (
        "one.rs",
        b"const A: i32 = 1; const B: i32 = 2;",
        TokenDemand::NodesOnly,
    ),
    (
        "two.rs",
        b"const F: fn() = || {}; const G: fn() = || {};",
        TokenDemand::WithTokens,
    ),
];

pub(crate) fn check<A>(adapter: &A)
where
    A: SyntaxTreeOutboundPort,
{
    assert_eq!(adapter.text("let λ = 1;".as_bytes()), Ok("let λ = 1;"));
    assert_eq!(adapter.text(&[0xff]), Err(WalkError::Rejected));
    let parser = A::Provider::from(adapter);
    let mut storage = parser.storage();
    let mut observer = Observer::default();
    assert_eq!(
        open(&parser, &mut observer, &mut storage, &[0xff]),
        Err(WalkError::Rejected)
    );
    assert_eq!(observer.seen, 0);
}

fn open<P>(
    parser: &P,
    observer: &mut Observer,
    storage: &mut P::Storage,
    source: &[u8],
) -> Result<(), WalkError>
where
    P: SyntaxTreeProviderServicePort,
{
    let (file, _, demand) = FILES[observer.seen];
    observer.begin_file();
    P::Session::from((parser, observer, storage)).open_tree(file.into(), source, demand)
}

pub(crate) fn check_files<A>(adapter: &A)
where
    A: SyntaxTreeOutboundPort,
{
    let parser = A::Provider::from(adapter);
    let mut storage = parser.storage();
    let mut observer = Observer::default();
    for (_, source, _) in FILES {
        assert_eq!(open(&parser, &mut observer, &mut storage, source), Ok(()));
    }
    assert_eq!(observer.seen, FILES.len());
}

#[derive(Default)]
struct Observer {
    seen: usize,
}
impl TreeConsumerServicePort for Observer {
    fn begin_file(&mut self) {
        assert!(self.seen < FILES.len());
    }
    type Walk<'a, T: SyntaxTreeServicePort + 'a> = Inspect<'a, T>;
}

struct Inspect<'a, T>(&'a mut Observer, &'a T);
impl<'a, T> From<(&'a mut Observer, &'a T)> for Inspect<'a, T> {
    fn from((observer, tree): (&'a mut Observer, &'a T)) -> Self {
        Self(observer, tree)
    }
}

fn child<N>(link: NodeLookup<N>) -> N {
    let NodeLookup::Found(node) = link else {
        panic!("missing production")
    };
    node
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for Inspect<'_, T> {
    fn walk(&mut self) -> Result<(), WalkError> {
        let tree = self.1;
        let (file, source, demand) = FILES[self.0.seen];
        assert_eq!(tree.source(), source);
        assert_eq!(<&str>::from(tree.file()), file);
        assert_eq!(tree.analysis_state(), TreeWork::default());
        let root = tree.root();
        assert!(tree.parent(root) == NodeLookup::Missing);
        assert_eq!(tree.child_count(root), Count(2));
        let first = child(tree.first_child(root));
        let second = child(tree.next_sibling(first));
        assert!(first != second);
        assert!(tree.prev_sibling(second) == NodeLookup::Found(first));
        assert!(tree.next_sibling(second) == NodeLookup::Missing);
        assert!(tree.parent(first) == NodeLookup::Found(root));
        assert!(tree.parent(second) == NodeLookup::Found(root));
        assert_eq!(tree.ordinal(second), Count(1));
        let field = tree.field(first);
        assert_eq!(tree.field_child_count(root, field), Count(2));
        assert!(tree.field_child(root, field, Count(0)) == NodeLookup::Found(first));
        assert!(tree.field_child(root, field, Count(1)) == NodeLookup::Found(second));
        assert!(tree.field_child(root, field, Count(2)) == NodeLookup::Missing);
        assert_eq!(tree.diagnostics(), &[]);
        assert_eq!(tree.analysis_state(), TreeWork::default());
        let expression = child(tree.child(first, Count(tree.child_count(first).0 - 1)));
        let pure = i64::from(self.0.seen == 0);
        assert_eq!(
            tree.fact(expression, SyntaxProperty::ExpressionPure)?,
            SyntaxValue::Number(pure.into())
        );
        assert_eq!(
            tree.fact(first, SyntaxProperty::ExpressionPure)?,
            SyntaxValue::Absent
        );
        assert_eq!(
            tree.analysis_state(),
            TreeWork {
                facts_queried: 2,
                ..TreeWork::default()
            }
        );
        match demand {
            TokenDemand::NodesOnly => assert_eq!(tree.analysis_state().tokens_scanned, 0),
            TokenDemand::WithTokens => check_tokens(tree),
        }
        self.0.seen += 1;
        Ok(())
    }
}

fn check_tokens(tree: &impl SyntaxTreeServicePort) {
    let root = tree.root();
    let count = tree.token_count(root);
    assert!(count.0 > 0);
    let indexed = tree.analysis_state();
    assert!(indexed.tokens_scanned > 0);
    let TokenLookup::Found(token) = tree.token(root, Count(0)) else {
        panic!("first lexeme")
    };
    assert_eq!(u32::from(token.span.start), 0);
    assert_eq!(tree.token(root, count), TokenLookup::Missing);
    assert_eq!(tree.analysis_state(), indexed);
    assert_eq!(tree.comments(), &[]);
    assert_eq!(tree.analysis_state(), indexed);
}
