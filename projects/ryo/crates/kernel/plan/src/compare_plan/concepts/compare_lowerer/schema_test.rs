//! Unit test proving deeply nested `CanonExpr` drops iteratively without stack overflow.

use super::schema::{CanonExpr, LinearCoeff, LinearTerm};

#[test]
fn deep_canon_expr_drops_iteratively() {
    let mut expr = CanonExpr::Number(LinearCoeff(1_i128));
    for _ in 0_usize..400_usize {
        expr = CanonExpr::Linear {
            constant: LinearCoeff(0_i128),
            terms: vec![LinearTerm {
                term: CanonExpr::Lower(Box::new(expr)),
                coeff: LinearCoeff(1_i128),
            }],
        };
    }
    drop(expr);
}
