def arm0():
    n = select.ast("bin-expr", tag = ["pluseq", "minuseq", "stareq", "slasheq", "percenteq", "ampeq", "pipeeq", "careteq", "shleq", "shreq"])
    a = field("lhs")
    inner = field("rhs", "bin-expr", through = ("paren-expr", "expr"), tag = ["plus", "minus", "star", "slash", "percent", "amp", "pipe", "caret", "shl", "shr"])
    operand = field("lhs")
    return n.has(a, inner.has(operand)).has(strip_suffix(n.op, "=").is_(inner.op), a.expression_key.is_(operand.expression_key), a.expression_pure.is_(1))

def arm1():
    n = select.ast("bin-expr", tag = ["pluseq", "stareq", "ampeq", "pipeeq", "careteq"])
    a = field("lhs")
    inner = field("rhs", "bin-expr", through = ("paren-expr", "expr"), tag = ["plus", "minus", "star", "slash", "percent", "amp", "pipe", "caret", "shl", "shr"])
    operand = field("rhs")
    return n.has(a, inner.has(operand)).has(strip_suffix(n.op, "=").is_(inner.op), a.expression_key.is_(operand.expression_key), a.expression_pure.is_(1))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress_scoped("clippy::misrefactored_assign_op,clippy::suspicious,clippy::all"),
)
