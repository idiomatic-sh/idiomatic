//! Dedicated regression tests closing all 10 Codex audit findings (`NP-03..NP-06`, `NP-16..NP-19`,
//! `NP-23`, `NP-34..NP-35`) and live GHC corpus regressions (`WalkError::Library` & `\cases`).

use crate::arena::{HsDraftArena, alloc_draft, append_child, draft_span, expand_end, expand_span};
use crate::state::HsParserState;
use crate::{
    HaskellField, HaskellFlag, HaskellLexKind, HaskellLexToken, HaskellNodeKind, HaskellParser,
    HaskellParserSession, HaskellParserStorage, HaskellTokenKind, MAX_RETAINED_CAPACITY,
    lex_haskell,
};
use ryo_parser::{
    FlatNode, ParseError, ParserServicePort as _, ParserSessionServicePort as _, ParserSource,
    ParserStorageServicePort as _, SourceOffset, TreeInvariantError,
};

/// Parse `src` into `storage` and return `(nodes, summary)` for structural CST assertions.
fn parse_nodes(
    src: &str,
    storage: &mut HaskellParserStorage,
) -> (
    Vec<FlatNode<HaskellNodeKind, HaskellField>>,
    crate::HaskellParseSummary,
) {
    let mut session = HaskellParserSession::from((&HaskellParser, storage));
    let parsed = session
        .parse(ParserSource::from(src))
        .expect("expected valid Haskell parse");
    (parsed.tree.as_slice().to_vec(), parsed.extra)
}

/// Extract source slice of a flat node.
fn node_slice(src: &str, node: FlatNode<HaskellNodeKind, HaskellField>) -> &str {
    let start = usize::try_from(u32::from(node.start())).expect("u32 fits usize");
    let end = usize::try_from(u32::from(node.end())).expect("u32 fits usize");
    src.get(start..end).expect("valid UTF-8 node slice")
}

/// Collect direct child indices of `parent_idx` inside flat preorder `nodes`.
fn direct_children(
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    parent_idx: usize,
) -> Vec<usize> {
    let mut out = Vec::new();
    let parent = nodes[parent_idx];
    let end = usize::try_from(u32::from(parent.subtree_end())).expect("u32 fits usize");
    let mut cursor = parent_idx.saturating_add(1_usize);
    while cursor < end {
        out.push(cursor);
        cursor = usize::try_from(u32::from(nodes[cursor].subtree_end())).expect("u32 fits usize");
    }
    out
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
    let mut storage = HaskellParser.storage();
    let (nodes, _summary) = parse_nodes(src, &mut storage);

    let df_idx = nodes
        .iter()
        .position(|node| node.kind() == HaskellNodeKind::DataFamily)
        .expect("DataFamily node");
    let df_children = direct_children(&nodes, df_idx);
    assert!(df_children.iter().any(
        |&idx| nodes[idx].field() == HaskellField::Name && node_slice(src, nodes[idx]) == "Key"
    ));
    assert!(df_children.iter().any(|&idx| {
        nodes[idx].field() == HaskellField::Kind && nodes[idx].kind() == HaskellNodeKind::Function
    }));

    let gadt_cons: Vec<usize> = nodes
        .iter()
        .enumerate()
        .filter_map(|(idx, node)| (node.kind() == HaskellNodeKind::GadtConstructor).then_some(idx))
        .collect();
    assert_eq!(gadt_cons.len(), 2_usize);
    let leaf_children = direct_children(&nodes, gadt_cons[0]);
    assert!(
        leaf_children
            .iter()
            .any(|&idx| nodes[idx].field() == HaskellField::Name
                && node_slice(src, nodes[idx]) == "Leaf")
    );
    assert!(leaf_children.iter().any(|&idx| {
        nodes[idx].field() == HaskellField::Type && nodes[idx].kind() == HaskellNodeKind::Function
    }));
    let node_children = direct_children(&nodes, gadt_cons[1]);
    assert!(
        node_children
            .iter()
            .any(|&idx| nodes[idx].kind() == HaskellNodeKind::Record)
    );
    assert!(
        node_children
            .iter()
            .any(|&idx| nodes[idx].field() == HaskellField::Result)
    );

    let role_idx = nodes
        .iter()
        .position(|node| node.kind() == HaskellNodeKind::RoleAnnotation)
        .expect("RoleAnnotation node");
    let roles: Vec<&str> = direct_children(&nodes, role_idx)
        .into_iter()
        .filter(|&idx| nodes[idx].kind() == HaskellNodeKind::TypeRole)
        .map(|idx| node_slice(src, nodes[idx]))
        .collect();
    assert_eq!(roles, vec!["nominal", "representational"]);

    let ti_idx = nodes
        .iter()
        .position(|node| node.kind() == HaskellNodeKind::TypeInstance)
        .expect("TypeInstance node");
    let ti_children = direct_children(&nodes, ti_idx);
    assert!(ti_children.iter().any(|&idx| {
        nodes[idx].field() == HaskellField::Type && nodes[idx].kind() == HaskellNodeKind::Apply
    }));
    assert!(ti_children.iter().any(
        |&idx| nodes[idx].field() == HaskellField::Result && node_slice(src, nodes[idx]) == "a"
    ));

    let eqs: Vec<usize> = nodes
        .iter()
        .enumerate()
        .filter_map(|(idx, node)| (node.kind() == HaskellNodeKind::Equation).then_some(idx))
        .collect();
    assert_eq!(eqs.len(), 2_usize);
    for eq_idx in eqs {
        let eq_children = direct_children(&nodes, eq_idx);
        assert!(
            eq_children
                .iter()
                .any(|&idx| nodes[idx].field() == HaskellField::Type)
        );
        assert!(
            eq_children
                .iter()
                .any(|&idx| nodes[idx].field() == HaskellField::Result)
        );
    }

    let bad_role = "module Bad where\ntype role Foo bogusRole\n";
    let mut session = HaskellParserSession::from((&HaskellParser, &mut storage));
    assert!(matches!(
        session.parse(ParserSource::from(bad_role)),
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
    let mut storage = HaskellParser.storage();
    let (nodes, _summary) = parse_nodes(src, &mut storage);

    let der_insts: Vec<usize> = nodes
        .iter()
        .enumerate()
        .filter_map(|(idx, node)| (node.kind() == HaskellNodeKind::DerivingInstance).then_some(idx))
        .collect();
    assert_eq!(der_insts.len(), 2_usize);
    assert!(
        direct_children(&nodes, der_insts[0])
            .iter()
            .any(|&idx| nodes[idx].kind() == HaskellNodeKind::DerivingStrategy)
    );
    assert!(
        direct_children(&nodes, der_insts[1])
            .iter()
            .any(|&idx| nodes[idx].kind() == HaskellNodeKind::Via)
    );

    let def_types_idx = nodes
        .iter()
        .position(|node| node.kind() == HaskellNodeKind::DefaultTypes)
        .expect("DefaultTypes node");
    let def_type_names: Vec<&str> = direct_children(&nodes, def_types_idx)
        .into_iter()
        .map(|idx| node_slice(src, nodes[idx]))
        .collect();
    assert_eq!(def_type_names, vec!["Int", "Double"]);
    let def_sig_idx = nodes
        .iter()
        .position(|node| node.kind() == HaskellNodeKind::DefaultSignature)
        .expect("DefaultSignature node");
    assert!(direct_children(&nodes, def_sig_idx).iter().any(|&idx| {
        nodes[idx].field() == HaskellField::Type && nodes[idx].kind() == HaskellNodeKind::Context
    }));

    let fi_idx = nodes
        .iter()
        .position(|node| node.kind() == HaskellNodeKind::ForeignImport)
        .expect("ForeignImport node");
    let fi_children = direct_children(&nodes, fi_idx);
    assert!(fi_children.iter().any(|&idx| {
        nodes[idx].kind() == HaskellNodeKind::CallingConvention
            && node_slice(src, nodes[idx]) == "ccall"
    }));
    assert!(fi_children.iter().any(|&idx| {
        nodes[idx].kind() == HaskellNodeKind::Safety && node_slice(src, nodes[idx]) == "unsafe"
    }));
    assert!(fi_children.iter().any(|&idx| {
        nodes[idx].kind() == HaskellNodeKind::Entity && node_slice(src, nodes[idx]) == "\"strlen\""
    }));
    let fi_sig = fi_children
        .iter()
        .copied()
        .find(|&idx| nodes[idx].kind() == HaskellNodeKind::Signature)
        .expect("ForeignImport Signature");
    assert!(direct_children(&nodes, fi_sig).iter().any(|&idx| {
        nodes[idx].field() == HaskellField::Name && node_slice(src, nodes[idx]) == "c_strlen"
    }));
    assert!(direct_children(&nodes, fi_sig).iter().any(|&idx| {
        nodes[idx].field() == HaskellField::Type && nodes[idx].kind() == HaskellNodeKind::Function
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
    let mut storage = HaskellParser.storage();
    let (nodes, _) = parse_nodes(src, &mut storage);

    // Record fields carry both Name and Type children
    let field_decls: Vec<usize> = nodes
        .iter()
        .enumerate()
        .filter_map(|(idx, node)| (node.kind() == HaskellNodeKind::FieldDecl).then_some(idx))
        .collect();
    assert_eq!(field_decls.len(), 2_usize);
    let f0 = direct_children(&nodes, field_decls[0]);
    assert!(
        f0.iter()
            .any(|&idx| nodes[idx].field() == HaskellField::Name
                && node_slice(src, nodes[idx]) == "name")
    );
    assert!(
        f0.iter()
            .any(|&idx| nodes[idx].field() == HaskellField::Type
                && nodes[idx].kind() == HaskellNodeKind::Constructor
                && node_slice(src, nodes[idx]) == "String")
    );
    let f1 = direct_children(&nodes, field_decls[1]);
    assert!(f1.iter().any(
        |&idx| nodes[idx].field() == HaskellField::Type && node_slice(src, nodes[idx]) == "Int"
    ));

    // Infix constructor carries LeftOperand, Operator, RightOperand
    let inf_idx = nodes
        .iter()
        .position(|node| node.kind() == HaskellNodeKind::Infix)
        .expect("Infix constructor");
    let inf_children = direct_children(&nodes, inf_idx);
    assert!(
        inf_children
            .iter()
            .any(|&idx| nodes[idx].field() == HaskellField::LeftOperand
                && node_slice(src, nodes[idx]) == "Int")
    );
    assert!(
        inf_children
            .iter()
            .any(|&idx| nodes[idx].field() == HaskellField::Operator
                && node_slice(src, nodes[idx]) == ":+:")
    );
    assert!(
        inf_children
            .iter()
            .any(|&idx| nodes[idx].field() == HaskellField::RightOperand
                && node_slice(src, nodes[idx]) == "Int")
    );

    // Prefix constructor preserves StrictField -> Parens -> Apply(Maybe, a)
    let strict_idx = nodes
        .iter()
        .position(|node| node.kind() == HaskellNodeKind::StrictField)
        .expect("StrictField in Box !(Maybe a)");
    let strict_children = direct_children(&nodes, strict_idx);
    assert_eq!(strict_children.len(), 1_usize);
    assert_eq!(nodes[strict_children[0]].kind(), HaskellNodeKind::Parens);
    let parens_children = direct_children(&nodes, strict_children[0]);
    assert_eq!(parens_children.len(), 1_usize);
    assert_eq!(nodes[parens_children[0]].kind(), HaskellNodeKind::Apply);
}

#[test]
fn np05_type_splices_parse_inner_expressions_and_reject_unterminated_eof() {
    let src = "module Np05 where\ntype Generated = $(makeType options)\n";
    let mut storage = HaskellParser.storage();
    let (nodes, _) = parse_nodes(src, &mut storage);
    let splice_idx = nodes
        .iter()
        .position(|node| node.kind() == HaskellNodeKind::Splice)
        .expect("Splice node");
    let children = direct_children(&nodes, splice_idx);
    assert_eq!(children.len(), 1_usize);
    assert_eq!(nodes[children[0]].field(), HaskellField::Expression);
    assert_eq!(nodes[children[0]].kind(), HaskellNodeKind::Apply);
    assert_eq!(node_slice(src, nodes[children[0]]), "makeType options");

    // Unterminated `$` at EOF and unclosed `$(` MUST fail with ParseError::Syntax
    for broken in [
        "module Bad where\ntype T = $",
        "module Bad where\ntype T = $(foo",
    ] {
        let mut session = HaskellParserSession::from((&HaskellParser, &mut storage));
        assert!(
            matches!(
                session.parse(ParserSource::from(broken)),
                Err(ParseError::Syntax { .. })
            ),
            "broken splice `{broken}` must fail with Syntax error"
        );
    }
}

#[test]
fn np06_arena_and_parser_state_fail_loudly_without_silent_fallbacks() {
    let mut draft = HsDraftArena::empty();
    let root = alloc_draft(
        &mut draft,
        HaskellNodeKind::Haskell,
        HaskellField::None,
        0_u32,
        1_u32,
    )
    .expect("alloc root");
    let child = alloc_draft(
        &mut draft,
        HaskellNodeKind::Variable,
        HaskellField::None,
        0_u32,
        1_u32,
    )
    .expect("alloc child");

    // OOB parent/child links fail explicitly
    assert!(matches!(
        append_child(&mut draft, 99_u32, child, HaskellField::None),
        Err(ParseError::InvalidTree(
            TreeInvariantError::NodeOutOfBounds { index: 99_u32, .. }
        ))
    ));
    assert!(matches!(
        append_child(&mut draft, root, 99_u32, HaskellField::None),
        Err(ParseError::InvalidTree(
            TreeInvariantError::NodeOutOfBounds { index: 99_u32, .. }
        ))
    ));
    // Self-link fails explicitly
    assert!(matches!(
        append_child(&mut draft, root, root, HaskellField::None),
        Err(ParseError::InvalidTree(_))
    ));
    // First link succeeds; duplicate attach fails explicitly (prevents cycles)
    assert_eq!(
        append_child(&mut draft, root, child, HaskellField::None),
        Ok(())
    );
    assert!(matches!(
        append_child(&mut draft, root, child, HaskellField::None),
        Err(ParseError::InvalidTree(_))
    ));
    // OOB span accessors and mutators fail explicitly (no (0, 0) fabrication)
    assert!(matches!(
        draft_span(&draft, 99_u32),
        Err(ParseError::InvalidTree(
            TreeInvariantError::NodeOutOfBounds { index: 99_u32, .. }
        ))
    ));
    assert!(matches!(
        expand_span(&mut draft, 99_u32, 0_u32, 1_u32),
        Err(ParseError::InvalidTree(
            TreeInvariantError::NodeOutOfBounds { index: 99_u32, .. }
        ))
    ));
    assert!(matches!(
        expand_end(&mut draft, 99_u32, 1_u32),
        Err(ParseError::InvalidTree(
            TreeInvariantError::NodeOutOfBounds { index: 99_u32, .. }
        ))
    ));

    // Empty layout stack closure and invalid token span lookup fail loudly
    let mut storage = HaskellParser.storage();
    let src = "\u{03bb}";
    let _summary = lex_haskell(ParserSource::from(src), &mut storage).expect("lex lambda");
    let mut state = HsParserState::new(src, &mut storage);
    assert!(matches!(
        state.close_layout(),
        Err(ParseError::UnbalancedBuilderFrame { .. })
    ));
    let non_utf8_tok = HaskellLexToken {
        start: SourceOffset::from(1_u32),
        end: SourceOffset::from(2_u32),
        col: 1_u32,
        kind: HaskellLexKind::VarId,
        flags: 0_u8,
    };
    assert!(matches!(
        state.tok_text(non_utf8_tok),
        Err(ParseError::InvalidTree(
            TreeInvariantError::NonUtf8Boundary { .. }
        ))
    ));
    let oob_tok = HaskellLexToken {
        start: SourceOffset::from(0_u32),
        end: SourceOffset::from(100_u32),
        col: 1_u32,
        kind: HaskellLexKind::VarId,
        flags: 0_u8,
    };
    assert!(matches!(
        state.tok_text(oob_tok),
        Err(ParseError::InvalidTree(
            TreeInvariantError::SpanOutOfSourceBounds { .. }
        ))
    ));
}

#[test]
fn np16_compact_list_comprehensions_disambiguated_from_quasiquotes() {
    let compact = concat!(
        "module Np16 where\n",
        "positive xs = [x|x <- xs, x > 0]\n",
        "elems es = [e|e <- es]\n",
        "nested xs = [x|x <- [1,2], x > 0]\n",
    );
    let mut storage = HaskellParser.storage();
    let (nodes, _) = parse_nodes(compact, &mut storage);
    let comp_count = nodes
        .iter()
        .filter(|node| node.kind() == HaskellNodeKind::ListComprehension)
        .count();
    assert_eq!(comp_count, 3_usize);
    assert!(
        nodes
            .iter()
            .all(|node| node.kind() != HaskellNodeKind::Quasiquote)
    );

    let with_qq = "{-# LANGUAGE QuasiQuotes #-}\nmodule Q where\nq = [raw|hello ] world|]\n";
    let (qq_nodes, _) = parse_nodes(with_qq, &mut storage);
    assert!(
        qq_nodes
            .iter()
            .any(|node| node.kind() == HaskellNodeKind::Quasiquote)
    );

    let no_qq = "{-# LANGUAGE NoQuasiQuotes #-}\nmodule N where\nf xs = [qq|qq <- xs]\n";
    let (no_qq_nodes, _) = parse_nodes(no_qq, &mut storage);
    assert!(
        no_qq_nodes
            .iter()
            .any(|node| node.kind() == HaskellNodeKind::ListComprehension)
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
    let mut storage = HaskellParser.storage();
    let (nodes, _) = parse_nodes(src, &mut storage);

    let cls_idx = nodes
        .iter()
        .position(|node| node.kind() == HaskellNodeKind::Class)
        .expect("Class node");
    let cls_children = direct_children(&nodes, cls_idx);
    let cls_names: Vec<&str> = cls_children
        .iter()
        .copied()
        .filter(|&idx| nodes[idx].field() == HaskellField::Name)
        .map(|idx| node_slice(src, nodes[idx]))
        .collect();
    assert_eq!(cls_names, vec!["Ordered"]);
    assert!(
        cls_children
            .iter()
            .any(|&idx| nodes[idx].field() == HaskellField::Context)
    );

    let inst_idx = nodes
        .iter()
        .position(|node| node.kind() == HaskellNodeKind::Instance)
        .expect("Instance node");
    let inst_children = direct_children(&nodes, inst_idx);
    let inst_name_nodes: Vec<usize> = inst_children
        .iter()
        .copied()
        .filter(|&idx| nodes[idx].field() == HaskellField::Name)
        .collect();
    assert_eq!(inst_name_nodes.len(), 1_usize);
    assert_eq!(node_slice(src, nodes[inst_name_nodes[0]]), "Show");
    let fat_arrow_pos = src.find("Show a =>").expect("context arrow") + "Show a =>".len();
    let name_start =
        usize::try_from(u32::from(nodes[inst_name_nodes[0]].start())).expect("u32 fits usize");
    assert!(
        name_start > fat_arrow_pos,
        "Instance Name must come from the head after `=>`, not the constraint context"
    );
    assert!(
        inst_children
            .iter()
            .any(|&idx| nodes[idx].field() == HaskellField::Context)
    );
}

#[test]
fn np18_contextual_keywords_recorded_in_token_masks() {
    let imp_only = "import qualified Data.Map as M\n";
    let mut storage = HaskellParser.storage();
    let (_nodes, imp_summary) = parse_nodes(imp_only, &mut storage);
    assert_eq!(
        imp_summary.tokens.contains(HaskellTokenKind::KwQualified),
        HaskellFlag::Yes
    );
    assert_eq!(
        imp_summary.tokens.contains(HaskellTokenKind::KwAs),
        HaskellFlag::Yes
    );
    assert_eq!(
        imp_summary.tokens.contains(HaskellTokenKind::VariableLex),
        HaskellFlag::No,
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
        HaskellTokenKind::KwQualified,
        HaskellTokenKind::KwAs,
        HaskellTokenKind::KwHiding,
        HaskellTokenKind::KwFamily,
        HaskellTokenKind::KwRole,
        HaskellTokenKind::KwNominal,
        HaskellTokenKind::KwRepresentational,
        HaskellTokenKind::KwPhantom,
        HaskellTokenKind::KwStock,
        HaskellTokenKind::KwAnyclass,
        HaskellTokenKind::KwVia,
        HaskellTokenKind::KwExport,
        HaskellTokenKind::KwForall,
        HaskellTokenKind::KwPattern,
        HaskellTokenKind::KwCases,
        HaskellTokenKind::KwRec,
        HaskellTokenKind::KwGroup,
        HaskellTokenKind::KwBy,
        HaskellTokenKind::KwUsing,
    ] {
        assert_eq!(
            summary.tokens.contains(kw),
            HaskellFlag::Yes,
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
    let mut storage = HaskellParser.storage();
    let (nodes, _) = parse_nodes(src, &mut storage);
    let quotes: Vec<&str> = nodes
        .iter()
        .filter(|node| {
            matches!(
                node.kind(),
                HaskellNodeKind::Quote | HaskellNodeKind::TypedQuote
            )
        })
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
    let mut storage = HaskellParser.storage();
    let op_src = "module Ops where\na = x +\u{2295} y\nb = x \u{2295}+ y\n";
    let _summary = lex_haskell(ParserSource::from(op_src), &mut storage).expect("lex mixed ops");
    let ops: Vec<&str> = storage
        .tokens()
        .iter()
        .filter(|tok| tok.kind == HaskellLexKind::VarSym)
        .map(|tok| {
            let start = usize::try_from(tok.start_u32()).expect("u32 fits usize");
            let end = usize::try_from(tok.end_u32()).expect("u32 fits usize");
            op_src.get(start..end).expect("valid slice")
        })
        .collect();
    assert_eq!(ops, vec!["+\u{2295}", "\u{2295}+"]);

    for (label, sep) in [("CR", "\r"), ("FF", "\x0c"), ("CRLF", "\r\n")] {
        let src = format!("x = 1{sep}y = 2{sep}");
        let (nodes, _) = parse_nodes(&src, &mut storage);
        let binds = nodes
            .iter()
            .filter(|node| node.kind() == HaskellNodeKind::Bind)
            .count();
        assert_eq!(
            binds, 2_usize,
            "{label} newline must reset layout column and separate declarations"
        );
    }
}

#[test]
fn np23_and_ghc_live_regressions_are_clean_and_bounded() {
    let mut storage = HaskellParser.storage();
    // Infix function decl previously failed with NonMonotonicSiblingSpan
    let infix_fn = "module Operator where\nx */ y = x\nf x = x */ ()\n";
    let (nodes, _) = parse_nodes(infix_fn, &mut storage);
    let fn_idx = nodes
        .iter()
        .position(|node| node.kind() == HaskellNodeKind::Function)
        .expect("Function node for `x */ y = x`");
    let fn_children = direct_children(&nodes, fn_idx);
    assert!(
        fn_children
            .iter()
            .any(|&idx| nodes[idx].field() == HaskellField::Name
                && node_slice(infix_fn, nodes[idx]) == "*/")
    );

    // GHC T20768 `\cases` guarded alternatives previously triggered infinite loop
    let t20768 = concat!(
        "module Main where\n",
        "main = do\n",
        "  putStrLn \\cases | 1 < 1 -> \"foo\"\n",
        "                  | otherwise -> \"bar\"\n",
    );
    let (_t_nodes, _t_summary) = parse_nodes(t20768, &mut storage);

    // Low-RSS hygiene & NP-23 retained capacity accounting
    let mut huge = String::from("module Big where\n");
    for idx in 0_usize..1_000_usize {
        huge.push('v');
        huge.push_str(&idx.to_string());
        huge.push_str(" = 1 + 2\n");
    }
    let (_huge_nodes, _huge_summary) = parse_nodes(&huge, &mut storage);
    // Transient parse scratch buffers are already cleared & shrink-capped before returning ParsedTree
    assert_eq!(usize::from(storage.draft.node_count()), 0_usize);
    assert_eq!(storage.frames.len(), 0_usize);
    assert_eq!(storage.layout.len(), 0_usize);
    storage.reset_storage();
    assert!(usize::from(storage.retained_capacity()) <= MAX_RETAINED_CAPACITY);
    assert!(storage.retained_bytes() <= HaskellParserStorage::max_retained_bytes());
}
