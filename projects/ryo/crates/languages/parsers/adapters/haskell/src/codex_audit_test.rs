//! Dedicated regression tests closing all 10 Codex audit findings (`NP-03..NP-06`, `NP-16..NP-19`,
//! `NP-23`, `NP-34..NP-35`) and live GHC corpus regressions (`WalkError::Library` & `\cases`).

use crate::arena;
use crate::draft_arena::HsDraftArena;
use crate::schema::{HsDraftNodeId, HsSourceSlice};
use crate::state::HsParserState;
use crate::{
    Field, LexFlag, LexFlags, LexKind, LexToken, MAX_RETAINED_CAPACITY, NodeKind, ParseSummary,
    Storage, Token, VisualCol,
};
use ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort as _;
use ryo_parser::flat_tree_validator::interface_test::ReferenceFlatTreeValidator;
use ryo_parser::tree::errors::{InvariantError, ParseError};
use ryo_parser::tree::schema::{SOURCE_OFFSET_ZERO, SourceOffset};
use ryo_parser::tree::types::{FlatNode, ParsedTree, ParserSource, SourceSpan};

fn parse_validated<'a>(
    storage: &'a mut Storage,
    source: ParserSource<'a>,
) -> Result<ParsedTree<'a, NodeKind, Field, ParseSummary>, ParseError> {
    let parsed = storage.parse(source)?;
    ReferenceFlatTreeValidator
        .validate_flat_tree(parsed.tree, source)
        .map_err(ParseError::InvalidTree)?;
    let extra = parsed.extra;
    ReferenceFlatTreeValidator
        .validate_monotonic_spans(
            source,
            storage.comment_spans().iter().map(|comment| SourceSpan {
                start: comment.start,
                end: comment.end,
            }),
        )
        .map_err(ParseError::InvalidTree)?;
    let tree = storage.tree()?;
    Ok(ParsedTree { tree, extra })
}

/// Parse `src` into `storage` and return `(nodes, summary)` for structural CST assertions.
fn parse_nodes(src: &str, storage: &mut Storage) -> (Vec<FlatNode<NodeKind, Field>>, ParseSummary) {
    let parsed = parse_validated(storage, ParserSource::from(src))
        .expect("expected valid Haskell parse");
    (parsed.tree.nodes.to_vec(), parsed.extra)
}

/// Extract source slice of a flat node.
fn node_slice(src: &str, node: FlatNode<NodeKind, Field>) -> &str {
    let start = usize::try_from(u32::from(node.start)).expect("u32 fits usize");
    let end = usize::try_from(u32::from(node.end)).expect("u32 fits usize");
    src.get(start..end).expect("valid UTF-8 node slice")
}

/// Collect direct child indices of `parent_idx` inside flat preorder `nodes`.
fn direct_children(nodes: &[FlatNode<NodeKind, Field>], parent_idx: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let parent = nodes[parent_idx];
    let end = usize::try_from(u32::from(parent.subtree_end)).expect("u32 fits usize");
    let mut cursor = parent_idx.saturating_add(1_usize);
    while cursor < end {
        out.push(cursor);
        cursor = usize::try_from(u32::from(nodes[cursor].subtree_end)).expect("u32 fits usize");
    }
    out
}

fn assert_type_instance_and_equations(src: &str, nodes: &[FlatNode<NodeKind, Field>]) {
    let ti_idx = nodes
        .iter()
        .position(|node| node.kind == NodeKind::TypeInstance)
        .expect("TypeInstance node");
    let ti_children = direct_children(nodes, ti_idx);
    assert!(
        ti_children.iter().any(|&idx| {
            nodes[idx].field == Field::Type && nodes[idx].kind == NodeKind::Apply
        })
    );
    assert!(
        ti_children
            .iter()
            .any(|&idx| nodes[idx].field == Field::Result && node_slice(src, nodes[idx]) == "a")
    );

    let eqs: Vec<usize> = nodes
        .iter()
        .enumerate()
        .filter_map(|(idx, node)| (node.kind == NodeKind::Equation).then_some(idx))
        .collect();
    assert_eq!(eqs.len(), 2_usize);
    for eq_idx in eqs {
        let eq_children = direct_children(nodes, eq_idx);
        assert!(
            eq_children
                .iter()
                .any(|&idx| nodes[idx].field == Field::Type)
        );
        assert!(
            eq_children
                .iter()
                .any(|&idx| nodes[idx].field == Field::Result)
        );
    }
}

#[test]
fn np03_data_family_gadt_role_and_type_family_declarations() {
    let src = concat!(
        "module Np03 where\n",
        "data family Key a :: Type -> Type\n",
        "data Tree a where\n",
        "  Leaf :: a -> Tree a\n",
        "  Node :: { left :: !(Tree a), right :: ~(Tree a) } -> Tree a\n",
        "  deriving stock (Eq, Show)\n",
        "type role Map nominal representational\n",
        "type instance Elem [a] = a\n",
        "type family Append xs ys where\n",
        "  Append '[] ys = ys\n",
        "  Append (x ': xs) ys = x ': Append xs ys\n",
    );
    let mut storage = Storage::empty();
    let (nodes, _summary) = parse_nodes(src, &mut storage);

    let df_idx = nodes
        .iter()
        .position(|node| node.kind == NodeKind::DataFamily)
        .expect("DataFamily node");
    let df_children = direct_children(&nodes, df_idx);
    assert!(
        df_children
            .iter()
            .any(|&idx| nodes[idx].field == Field::Name && node_slice(src, nodes[idx]) == "Key")
    );
    assert!(df_children.iter().any(|&idx| {
        nodes[idx].field == Field::Kind && nodes[idx].kind == NodeKind::Function
    }));

    let gadt_cons: Vec<usize> = nodes
        .iter()
        .enumerate()
        .filter_map(|(idx, node)| (node.kind == NodeKind::GadtConstructor).then_some(idx))
        .collect();
    assert_eq!(gadt_cons.len(), 2_usize);
    let leaf_children = direct_children(&nodes, gadt_cons[0]);
    assert!(
        leaf_children
            .iter()
            .any(|&idx| nodes[idx].field == Field::Name && node_slice(src, nodes[idx]) == "Leaf")
    );
    assert!(leaf_children.iter().any(|&idx| {
        nodes[idx].field == Field::Type && nodes[idx].kind == NodeKind::Function
    }));
    let node_children = direct_children(&nodes, gadt_cons[1]);
    assert!(
        node_children
            .iter()
            .any(|&idx| nodes[idx].kind == NodeKind::Record)
    );
    assert!(
        node_children
            .iter()
            .any(|&idx| nodes[idx].field == Field::Result)
    );

    let role_idx = nodes
        .iter()
        .position(|node| node.kind == NodeKind::RoleAnnotation)
        .expect("RoleAnnotation node");
    let roles: Vec<&str> = direct_children(&nodes, role_idx)
        .into_iter()
        .filter(|&idx| nodes[idx].kind == NodeKind::TypeRole)
        .map(|idx| node_slice(src, nodes[idx]))
        .collect();
    assert_eq!(roles, vec!["nominal", "representational"]);

    assert_type_instance_and_equations(src, &nodes);

    let bad_role = "module Bad where\ntype role Foo bogusRole\n";
    assert!(matches!(
        parse_validated(&mut storage, ParserSource::from(bad_role)),
        Err(ParseError::Syntax { .. })
    ));
}

#[test]
fn np03_standalone_deriving_default_and_foreign_declarations() {
    let src = concat!(
        "module Np03b where\n",
        "deriving stock instance Eq a => Eq (Box a)\n",
        "deriving via (Identity a) instance Show a => Show (Box a)\n",
        "default (Int, Double)\n",
        "class Pretty a where\n",
        "  default pretty :: Show a => a -> String\n",
        "foreign import ccall unsafe \"strlen\"\n",
        "  c_strlen :: CString -> IO CSize\n",
        "foreign export ccall \"my_cb\" myCb :: Int -> IO ()\n",
    );
    let mut storage = Storage::empty();
    let (nodes, _summary) = parse_nodes(src, &mut storage);

    let der_insts: Vec<usize> = nodes
        .iter()
        .enumerate()
        .filter_map(|(idx, node)| (node.kind == NodeKind::DerivingInstance).then_some(idx))
        .collect();
    assert_eq!(der_insts.len(), 2_usize);
    assert!(
        direct_children(&nodes, der_insts[0])
            .iter()
            .any(|&idx| nodes[idx].kind == NodeKind::DerivingStrategy)
    );
    assert!(
        direct_children(&nodes, der_insts[1])
            .iter()
            .any(|&idx| nodes[idx].kind == NodeKind::Via)
    );

    let def_types_idx = nodes
        .iter()
        .position(|node| node.kind == NodeKind::DefaultTypes)
        .expect("DefaultTypes node");
    let def_type_names: Vec<&str> = direct_children(&nodes, def_types_idx)
        .into_iter()
        .map(|idx| node_slice(src, nodes[idx]))
        .collect();
    assert_eq!(def_type_names, vec!["Int", "Double"]);
    let def_sig_idx = nodes
        .iter()
        .position(|node| node.kind == NodeKind::DefaultSignature)
        .expect("DefaultSignature node");
    assert!(direct_children(&nodes, def_sig_idx).iter().any(|&idx| {
        nodes[idx].field == Field::Type && nodes[idx].kind == NodeKind::Context
    }));

    let fi_idx = nodes
        .iter()
        .position(|node| node.kind == NodeKind::ForeignImport)
        .expect("ForeignImport node");
    let fi_children = direct_children(&nodes, fi_idx);
    assert!(fi_children.iter().any(|&idx| {
        nodes[idx].kind == NodeKind::CallingConvention && node_slice(src, nodes[idx]) == "ccall"
    }));
    assert!(fi_children.iter().any(|&idx| {
        nodes[idx].kind == NodeKind::Safety && node_slice(src, nodes[idx]) == "unsafe"
    }));
    assert!(fi_children.iter().any(|&idx| {
        nodes[idx].kind == NodeKind::Entity && node_slice(src, nodes[idx]) == "\"strlen\""
    }));
    let fi_sig = fi_children
        .iter()
        .copied()
        .find(|&idx| nodes[idx].kind == NodeKind::Signature)
        .expect("ForeignImport Signature");
    assert!(direct_children(&nodes, fi_sig).iter().any(|&idx| {
        nodes[idx].field == Field::Name && node_slice(src, nodes[idx]) == "c_strlen"
    }));
    assert!(direct_children(&nodes, fi_sig).iter().any(|&idx| {
        nodes[idx].field == Field::Type && nodes[idx].kind == NodeKind::Function
    }));
}

#[test]
fn np04_constructor_fields_prefix_args_and_infix_operands_preserve_types() {
    let src = concat!(
        "module Np04 where\n",
        "data User = User { name :: String, age :: Int }\n",
        "data Pair = Int :+: Int\n",
        "data Box a = Box !(Maybe a)\n",
    );
    let mut storage = Storage::empty();
    let (nodes, _) = parse_nodes(src, &mut storage);

    let field_decls: Vec<usize> = nodes
        .iter()
        .enumerate()
        .filter_map(|(idx, node)| (node.kind == NodeKind::FieldDecl).then_some(idx))
        .collect();
    assert_eq!(field_decls.len(), 2_usize);
    let f0 = direct_children(&nodes, field_decls[0]);
    assert!(
        f0.iter()
            .any(|&idx| nodes[idx].field == Field::Name && node_slice(src, nodes[idx]) == "name")
    );
    assert!(f0.iter().any(|&idx| nodes[idx].field == Field::Type
        && nodes[idx].kind == NodeKind::Constructor
        && node_slice(src, nodes[idx]) == "String"));
    let f1 = direct_children(&nodes, field_decls[1]);
    assert!(
        f1.iter()
            .any(|&idx| nodes[idx].field == Field::Type && node_slice(src, nodes[idx]) == "Int")
    );

    let inf_idx = nodes
        .iter()
        .position(|node| node.kind == NodeKind::Infix)
        .expect("Infix constructor");
    let inf_children = direct_children(&nodes, inf_idx);
    assert!(inf_children.iter().any(
        |&idx| nodes[idx].field == Field::LeftOperand && node_slice(src, nodes[idx]) == "Int"
    ));
    assert!(
        inf_children
            .iter()
            .any(|&idx| nodes[idx].field == Field::Operator
                && node_slice(src, nodes[idx]) == ":+:")
    );
    assert!(
        inf_children
            .iter()
            .any(|&idx| nodes[idx].field == Field::RightOperand
                && node_slice(src, nodes[idx]) == "Int")
    );

    let strict_idx = nodes
        .iter()
        .position(|node| node.kind == NodeKind::StrictField)
        .expect("StrictField in Box !(Maybe a)");
    let strict_children = direct_children(&nodes, strict_idx);
    assert_eq!(strict_children.len(), 1_usize);
    assert_eq!(nodes[strict_children[0]].kind, NodeKind::Parens);
    let parens_children = direct_children(&nodes, strict_children[0]);
    assert_eq!(parens_children.len(), 1_usize);
    assert_eq!(nodes[parens_children[0]].kind, NodeKind::Apply);
}

#[test]
fn np05_type_splices_parse_inner_expressions_and_reject_unterminated_eof() {
    let src = "module Np05 where\ntype Generated = $(makeType options)\n";
    let mut storage = Storage::empty();
    let (nodes, _) = parse_nodes(src, &mut storage);
    let splice_idx = nodes
        .iter()
        .position(|node| node.kind == NodeKind::Splice)
        .expect("Splice node");
    let children = direct_children(&nodes, splice_idx);
    assert_eq!(children.len(), 1_usize);
    assert_eq!(nodes[children[0]].field, Field::Expression);
    assert_eq!(nodes[children[0]].kind, NodeKind::Apply);
    assert_eq!(node_slice(src, nodes[children[0]]), "makeType options");

    for broken in [
        "module Bad where\ntype T = $",
        "module Bad where\ntype T = $(foo",
    ] {
        assert!(
            matches!(
                parse_validated(&mut storage, ParserSource::from(broken)),
                Err(ParseError::Syntax { .. })
            ),
            "broken splice `{broken}` must fail with Syntax error"
        );
    }
}

fn assert_parser_state_token_bounds() {
    let mut storage = Storage::empty();
    let src = "\u{03bb}";
    let _summary = storage.lex(ParserSource::from(src)).expect("lex lambda");
    let mut state = HsParserState::new(HsSourceSlice(src), &mut storage.scratch);
    assert!(matches!(
        state.close_layout(),
        Err(ParseError::UnbalancedBuilderFrame { .. })
    ));
    let non_utf8_tok = LexToken {
        start: SourceOffset::from(1_u32),
        end: SourceOffset::from(2_u32),
        col: VisualCol::FIRST,
        kind: LexKind::VarId,
        flags: LexFlags::EMPTY,
    };
    assert!(matches!(
        state.tok_text(non_utf8_tok),
        Err(ParseError::InvalidTree(
            InvariantError::NonUtf8Boundary { .. }
        ))
    ));
    let oob_tok = LexToken {
        start: SOURCE_OFFSET_ZERO,
        end: SourceOffset::from(100_u32),
        col: VisualCol::FIRST,
        kind: LexKind::VarId,
        flags: LexFlags::EMPTY,
    };
    assert!(matches!(
        state.tok_text(oob_tok),
        Err(ParseError::InvalidTree(
            InvariantError::SpanOutOfSourceBounds { .. }
        ))
    ));
}

#[test]
fn np06_arena_and_parser_state_fail_loudly_without_silent_fallbacks() {
    let mut draft = HsDraftArena::empty();
    let root = arena::alloc_draft(
        &mut draft,
        NodeKind::Haskell,
        Field::None,
        SOURCE_OFFSET_ZERO,
        SourceOffset::from(1_u32),
    )
    .expect("alloc root");
    let child = arena::alloc_draft(
        &mut draft,
        NodeKind::Variable,
        Field::None,
        SOURCE_OFFSET_ZERO,
        SourceOffset::from(1_u32),
    )
    .expect("alloc child");

    assert!(matches!(
        arena::append_child(&mut draft, HsDraftNodeId(99_u32), child, Field::None),
        Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
            index: 99_u32,
            ..
        }))
    ));
    assert!(matches!(
        arena::append_child(&mut draft, root, HsDraftNodeId(99_u32), Field::None),
        Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
            index: 99_u32,
            ..
        }))
    ));
    assert!(matches!(
        arena::append_child(&mut draft, root, root, Field::None),
        Err(ParseError::InvalidTree(_))
    ));
    assert_eq!(
        arena::append_child(&mut draft, root, child, Field::None),
        Ok(())
    );
    assert!(matches!(
        arena::append_child(&mut draft, root, child, Field::None),
        Err(ParseError::InvalidTree(_))
    ));
    assert!(matches!(
        arena::draft_span(&draft, HsDraftNodeId(99_u32)),
        Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
            index: 99_u32,
            ..
        }))
    ));
    assert!(matches!(
        arena::expand_span(
            &mut draft,
            HsDraftNodeId(99_u32),
            SOURCE_OFFSET_ZERO,
            SourceOffset::from(1_u32),
        ),
        Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
            index: 99_u32,
            ..
        }))
    ));
    assert!(matches!(
        arena::expand_end(&mut draft, HsDraftNodeId(99_u32), SourceOffset::from(1_u32)),
        Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
            index: 99_u32,
            ..
        }))
    ));

    assert_parser_state_token_bounds();
}

#[test]
fn np16_compact_list_comprehensions_disambiguated_from_quasiquotes() {
    let compact = concat!(
        "module Np16 where\n",
        "positive xs = [x|x <- xs, x > 0]\n",
        "elems es = [e|e <- es]\n",
        "nested xs = [x|x <- [1,2], x > 0]\n",
    );
    let mut storage = Storage::empty();
    let (nodes, _) = parse_nodes(compact, &mut storage);
    let comp_count = nodes
        .iter()
        .filter(|node| node.kind == NodeKind::ListComprehension)
        .count();
    assert_eq!(comp_count, 3_usize);
    assert!(nodes.iter().all(|node| node.kind != NodeKind::Quasiquote));

    let with_qq = "{-# LANGUAGE QuasiQuotes #-}\nmodule Q where\nq = [raw|hello ] world|]\n";
    let (qq_nodes, _) = parse_nodes(with_qq, &mut storage);
    assert!(
        qq_nodes
            .iter()
            .any(|node| node.kind == NodeKind::Quasiquote)
    );

    let no_qq = "{-# LANGUAGE NoQuasiQuotes #-}\nmodule N where\nf xs = [qq|qq <- xs]\n";
    let (no_qq_nodes, _) = parse_nodes(no_qq, &mut storage);
    assert!(
        no_qq_nodes
            .iter()
            .any(|node| node.kind == NodeKind::ListComprehension)
    );
}

#[test]
fn np17_class_and_instance_constraints_are_not_declaration_names() {
    let src = concat!(
        "module Np17 where\n",
        "class Eq a => Ordered a where\n",
        "  compareValue :: a -> a -> Ordering\n",
        "instance Show a => Show (Box a) where\n",
        "  show _ = \"Box\"\n",
    );
    let mut storage = Storage::empty();
    let (nodes, _) = parse_nodes(src, &mut storage);

    let cls_idx = nodes
        .iter()
        .position(|node| node.kind == NodeKind::Class)
        .expect("Class node");
    let cls_children = direct_children(&nodes, cls_idx);
    let cls_names: Vec<&str> = cls_children
        .iter()
        .copied()
        .filter(|&idx| nodes[idx].field == Field::Name)
        .map(|idx| node_slice(src, nodes[idx]))
        .collect();
    assert_eq!(cls_names, vec!["Ordered"]);
    assert!(
        cls_children
            .iter()
            .any(|&idx| nodes[idx].field == Field::Context)
    );

    let inst_idx = nodes
        .iter()
        .position(|node| node.kind == NodeKind::Instance)
        .expect("Instance node");
    let inst_children = direct_children(&nodes, inst_idx);
    let inst_name_nodes: Vec<usize> = inst_children
        .iter()
        .copied()
        .filter(|&idx| nodes[idx].field == Field::Name)
        .collect();
    assert_eq!(inst_name_nodes.len(), 1_usize);
    assert_eq!(node_slice(src, nodes[inst_name_nodes[0]]), "Show");
    let fat_arrow_pos = src.find("Show a =>").expect("context arrow") + "Show a =>".len();
    let name_start =
        usize::try_from(u32::from(nodes[inst_name_nodes[0]].start)).expect("u32 fits usize");
    assert!(
        name_start > fat_arrow_pos,
        "Instance Name must come from the head after `=>`, not the constraint context"
    );
    assert!(
        inst_children
            .iter()
            .any(|&idx| nodes[idx].field == Field::Context)
    );
}

#[test]
fn np18_contextual_keywords_recorded_in_token_masks() {
    let imp_only = "import qualified Data.Map as M\n";
    let mut storage = Storage::empty();
    let (_nodes, imp_summary) = parse_nodes(imp_only, &mut storage);
    assert_eq!(
        imp_summary.tokens.contains(Token::KwQualified),
        LexFlag::Yes
    );
    assert_eq!(imp_summary.tokens.contains(Token::KwAs), LexFlag::Yes);
    assert_eq!(
        imp_summary.tokens.contains(Token::VariableLex),
        LexFlag::No,
        "contextual keywords `qualified` and `as` must not leak as VariableLex"
    );

    let full = concat!(
        "module Np18 where\n",
        "import qualified Data.Map as M hiding (lookup)\n",
        "data family F a\n",
        "type role T nominal representational phantom\n",
        "newtype Wrap a = Wrap a deriving stock (Eq) deriving anyclass (Show) deriving (Ord) via a\n",
        "foreign export ccall \"f\" f :: forall a. a -> a\n",
        "pattern P x = Just x\n",
        "g = \\cases x -> x\n",
        "h = do\n",
        "  rec\n",
        "    x <- pure 1\n",
        "  pure [x | x <- [1], then group by x using groupWith]\n",
    );
    let (_full_nodes, summary) = parse_nodes(full, &mut storage);
    for kw in [
        Token::KwQualified,
        Token::KwAs,
        Token::KwHiding,
        Token::KwFamily,
        Token::KwRole,
        Token::KwNominal,
        Token::KwRepresentational,
        Token::KwPhantom,
        Token::KwStock,
        Token::KwAnyclass,
        Token::KwVia,
        Token::KwExport,
        Token::KwForall,
        Token::KwPattern,
        Token::KwCases,
        Token::KwRec,
        Token::KwGroup,
        Token::KwBy,
        Token::KwUsing,
    ] {
        assert_eq!(
            summary.tokens.contains(kw),
            LexFlag::Yes,
            "contextual keyword {kw:?} must be set in summary.tokens"
        );
    }
}

#[test]
fn np19_th_quotations_handle_strings_chars_and_nested_comments() {
    let src = concat!(
        "module Np19 where\n",
        "q1 = [|| \"||]\" ||]\n",
        "q2 = [| let x = 1 {- |] -} in x |]\n",
        "q3 = [| let c = '|' ; s = \"|]\" {- {- |] -} -} -- |]\n in x' |]\n",
        "q4 = [|| let x = 1 {- ||] -} -- ||]\n in \"||]\" ||]\n",
    );
    let mut storage = Storage::empty();
    let (nodes, _) = parse_nodes(src, &mut storage);
    let quotes: Vec<&str> = nodes
        .iter()
        .filter(|node| matches!(node.kind, NodeKind::Quote | NodeKind::TypedQuote))
        .map(|&node| node_slice(src, node))
        .collect();
    assert_eq!(quotes.len(), 4_usize);
    assert_eq!(quotes[0], "[|| \"||]\" ||]");
    assert_eq!(quotes[1], "[| let x = 1 {- |] -} in x |]");
    assert!(quotes[2].ends_with("in x' |]"));
    assert!(quotes[3].ends_with("in \"||]\" ||]"));
}

#[test]
fn np34_np35_mixed_unicode_ops_and_cr_ff_layout_newlines() {
    let mut storage = Storage::empty();
    let op_src = "module Ops where\na = x +\u{2295} y\nb = x \u{2295}+ y\n";
    let _summary = storage
        .lex(ParserSource::from(op_src))
        .expect("lex mixed ops");
    let ops: Vec<&str> = storage
        .tokens()
        .iter()
        .filter(|tok| tok.kind == LexKind::VarSym)
        .map(|tok| {
            let start = usize::try_from(u32::from(tok.start)).expect("u32 fits usize");
            let end = usize::try_from(u32::from(tok.end)).expect("u32 fits usize");
            op_src.get(start..end).expect("valid slice")
        })
        .collect();
    assert_eq!(ops, vec!["+\u{2295}", "\u{2295}+"]);

    for (label, sep) in [("CR", "\r"), ("FF", "\x0c"), ("CRLF", "\r\n")] {
        let src = format!("x = 1{sep}y = 2{sep}");
        let (nodes, _) = parse_nodes(&src, &mut storage);
        let binds = nodes
            .iter()
            .filter(|node| node.kind == NodeKind::Bind)
            .count();
        assert_eq!(
            binds, 2_usize,
            "{label} newline must reset layout column and separate declarations"
        );
    }
}

#[test]
fn np23_and_ghc_live_regressions_are_clean_and_bounded() {
    let mut storage = Storage::empty();
    let infix_fn = "module Operator where\nx */ y = x\nf x = x */ ()\n";
    let (nodes, _) = parse_nodes(infix_fn, &mut storage);
    let fn_idx = nodes
        .iter()
        .position(|node| node.kind == NodeKind::Function)
        .expect("Function node for `x */ y = x`");
    let fn_children = direct_children(&nodes, fn_idx);
    assert!(
        fn_children
            .iter()
            .any(|&idx| nodes[idx].field == Field::Name
                && node_slice(infix_fn, nodes[idx]) == "*/")
    );

    let t20768 = concat!(
        "module Main where\n",
        "main = do\n",
        "  putStrLn \\cases | 1 < 1 -> \"foo\"\n",
        "                  | otherwise -> \"bar\"\n",
    );
    let (_t_nodes, _t_summary) = parse_nodes(t20768, &mut storage);

    let mut huge = String::from("module Big where\n");
    for idx in 0_usize..1_000_usize {
        huge.push('v');
        huge.push_str(&idx.to_string());
        huge.push_str(" = 1 + 2\n");
    }
    let (_huge_nodes, _huge_summary) = parse_nodes(&huge, &mut storage);
    assert_eq!(usize::from(storage.scratch.draft.node_count()), 0_usize);
    assert_eq!(storage.scratch.frames.len(), 0_usize);
    assert_eq!(storage.scratch.layout.len(), 0_usize);
    storage.reset_storage();
    assert!(usize::from(storage.retained_capacity()) <= MAX_RETAINED_CAPACITY);
}
