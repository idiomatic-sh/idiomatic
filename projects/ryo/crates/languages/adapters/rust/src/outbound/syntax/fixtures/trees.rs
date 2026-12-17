//! The trees of the sources the tests of the domain read, written by hand in the language's kinds, so those tests depend on no parser.
//! The adapter of the port is held to them: its test makes the table of each source and compares it element by element.

use super::script::Piece;

mod bindings;
mod control;
mod expressions;
mod items;
mod modules;
mod signatures;
mod uses;

/// The tree of `source`; none when no tree is written for it.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn tree_of(source: &str) -> Option<Piece> {
    signatures::tree_of(source)
        .or_else(|| expressions::tree_of(source))
        .or_else(|| modules::tree_of(source))
        .or_else(|| control::tree_of(source))
        .or_else(|| uses::tree_of(source))
        .or_else(|| items::tree_of(source))
        .or_else(|| bindings::tree_of(source))
}

#[test]
fn every_syntax_family_reconstructs_its_sources() {
    // Keep this independent inventory when changing an oracle. An empty table
    // or a lookup which silently drops a spelling must fail the contract.
    for source in [
        // bindings
        "fn f() { let S { a } = s; }",
        "fn f() { let a = 1; }",
        "fn f() { let x = 1; }",
        "fn f() { let MAX = 1; }",
        // control
        "fn f() { 'a: loop {} }",
        "fn f() { match x { _ => 1 } }",
        "fn f() { let a = b else { return }; }",
        "fn f() { if a {} }",
        "fn f() { if a {} else {} }",
        "fn f() { loop {} }",
        "fn f() { for a in b {} }",
        "fn f() { match x { _ if y => 1 } }",
        "impl A for B {}",
        // expressions
        "fn f() { g(); }",
        "#[a] fn f() {}",
        "fn f() { g(1); }",
        "fn f() { S { a: 1 }; }",
        "fn f() { 1 }",
        "fn f() { x.y; }",
        "fn f() { a.b(); }",
        "fn f() { a + b; }",
        "fn f() { a[b]; }",
        "fn f() { a..b; }",
        "fn f() { S { ..a }; }",
        "#[cfg(unix)] fn f() {}",
        "fn one() {}\nstruct S;\nimpl S {\n    fn two(&self) {}\n}\n",
        // items
        "impl T { fn f() {} }",
        "struct S { a: u8 }",
        "struct S(u8);",
        "enum E { A }",
        // modules
        "fn f() { a::b(); }",
        "fn f() { g::<u8>(); }",
        "mod m { fn f() {} }",
        "fn f() { a::g(); }",
        "mod r#type;\nuse crate::r#type::r#enum;\n",
        "mod a;\nmod b { mod c; }\n#[path = \"x/y.rs\"] mod d;\n",
        "mod outer { mod inner { fn f() { self::a::b(); } } }\n",
        // signatures
        "fn f() {}",
        "pub fn f() {}",
        "fn f<'a>() {}",
        "extern \"C\" fn f() {}",
        "fn f<T>() {}",
        "fn f() where T: A {}",
        "fn f(a: u8) {}",
        "fn f() -> u8 {}",
        "fn f<T: A>() {}",
        "fn f<T = u8>() {}",
        "fn f<const N: usize = 1>() {}",
        "fn run() {}",
        "fn run(value: u8) {}",
        "fn run() -> u8 { 0 }",
        "fn f(a: u32) {}",
        "fn f((a, b): (u32, u32)) {}",
        "fn f( {",
        // uses
        "use a as b;",
        "use a::{b};",
        "use a;",
        "use a::{b, c, d};",
        "use a::b;",
        "use crate::a::{b, c as d, self};\nuse super::*;\nfn f() { crate::m::g(); Self::x(); single(); <T as Tr>::f(); }\n",
        "use crate::a::{b, c};\nfn f() { crate :: m\n    ::g::<u8>(); }\n",
        "fn f() { use a; { use b; } mod m { use c; } }",
    ] {
        let tree = tree_of(source).expect("a scripted source has a matching tree");
        assert_eq!(super::script::text_of(&tree), source);
    }
}
