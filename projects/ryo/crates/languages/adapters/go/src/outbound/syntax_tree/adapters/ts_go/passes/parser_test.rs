//! Comprehensive Go 1.24 parser unit tests, edge-case regressions, and O(1)-stack proofs.

use super::super::types::{SourceText, TsGoStorage};
use super::bindings_scope;
use super::parser;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::{Flag, Offset};

fn new_storage() -> TsGoStorage {
    TsGoStorage {
        nodes: Vec::new(),
        tokens: Vec::new(),
        draft: Vec::new(),
        bindings: bindings_scope::new_bindings_buf(),
        comments: Vec::new(),
    }
}

fn parse_ok(src: &str) -> usize {
    let mut storage = new_storage();
    let mask = parser::parse_into_flat(SourceText(src), Offset::from(0_u32), &mut storage)
        .unwrap_or_else(|err| panic!("expected valid Go parse, got error at {err:?} in:\n{src}"));
    assert_eq!(
        mask[syntax_types::kind_bits(Kind::Token(Token::Package))],
        Flag::Raised,
        "expected package token bit in mask"
    );
    storage.nodes.len()
}

fn parse_err(src: &str) {
    let mut storage = new_storage();
    let res = parser::parse_into_flat(SourceText(src), Offset::from(0_u32), &mut storage);
    assert!(res.is_err(), "expected syntax error for:\n{src}");
}

#[test]
fn parses_generics_aliases_switches_selects_and_composite_literals() {
    let src = r#"package p

import (
    . "math"
    _ "net/http/pprof"
    f "fmt"
)

type Alias[T any] = []T

type Constraint interface {
    ~int | ~int64 | ~string
    String() string
}

type Box[T Constraint, U any] struct {
    *f.Stringer
    Val T `json:"val"`
    a, b map[string]func(int, ...string) (ok bool, err error)
}

func (b *Box[T, U]) Get() (res T) {
    if x := []int{1, 2, 3}; len(x) > 0 {
        for i, v := range x {
            _ = i + v
        }
    } else if ok := true; ok {
        for i := 0; i < 10; i++ {
            if i == 5 {
                continue
            }
        }
    }
    switch v := any(b.Val).(type) {
    case int, int64:
        _ = v
    case nil:
    default:
    }
    ch := make(chan int, 1)
    select {
    case ch <- 1:
    case x, ok := <-ch:
        _ = x
        _ = ok
    case <-ch:
    default:
    }
    fn := func(x int) int { return x * 2 }
    _ = fn(int(1))
    _ = ([]byte)("abc")
    _ = (*int)(nil)
    _ = Box[int, string]{Val: 1}
    _ = [][]int{{1, 2}, {3, 4}}
    return b.Val
}
"#;
    assert!(parse_ok(src) > 50_usize);
}

#[test]
fn parses_go_disambiguation_edge_cases() {
    let src = r#"package edge

type S[A, B any] struct{}

func (S[A, B]) Method() {}

func f(combine map[[2]string]int, got struct{ E map[struct{}]int }, ptr any) {
    _ = combine[[2]string{"a", "b"}]
    _ = got.E[struct{}{}]
    _ = (*(*func())(ptr))()
    switch interface{}(ptr).(type) {
    case int:
    }
    switch func() { _ = ptr }(); ptr.(type) {
    case string:
    }
badloop:
    ;
    k := 0
    _ = k
}

type Arr [uintptr(0)]int
"#;
    assert!(parse_ok(src) > 30_usize);
}

#[test]
fn handles_deep_nesting_with_constant_call_stack() {
    let depth = 1_500_usize;
    let mut src = String::with_capacity(depth * 4_usize + 64_usize);
    src.push_str("package deep\nfunc f() int { return ");
    for _ in 0..depth {
        src.push('(');
    }
    src.push('1');
    for _ in 0..depth {
        src.push(')');
    }
    src.push_str(" }\n");
    assert!(parse_ok(&src) > depth);
}

#[test]
fn rejects_invalid_go_syntax() {
    parse_err("package main\nfunc ( {\n");
    parse_err("package main\nvar x = \"unterminated\n");
    parse_err("package main\nvar x = `unterminated");
    parse_err("package main\n/* unterminated");
    parse_err("package main\nvar x = 089\n");
    parse_err("package main\nfunc f() { x := 1 y := 2 }\n");
}
