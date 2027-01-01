load("python/ruff/noqa-directives.star", "suppress")

FLOAT_ONE = "fbff0000000000000"
FLOAT_ZERO = ["f8000000000000000", "f7fffffffffffffff"]

def arm0():
    e2 = field("elts", "constant")
    e1 = field("elts", "constant", expression_key = e2.expression_key, start = lt(e2.start))
    return select.ast("set").has(e2, e1.first()).emit(e2)

def arm1():
    e2 = field("elts", "constant")
    e1 = field("elts", "constant", numeric_order = e2.numeric_order, start = lt(e2.start))
    return select.ast("set").has(e2, e1.first()).emit(e2)

def dup_pair(e1_preds, e2_cond_fn):
    e1 = field("elts", "constant", **e1_preds)
    e2 = field("elts", "constant")
    return select.ast("set").has(e1.first(), e2).has(e1.start.is_(lt(e2.start)), *e2_cond_fn(e2)).emit(e2)

QUERY = query(
    [
        arm0(),
        arm1(),
        dup_pair({"text": "True"}, lambda e2: [e2.numeric_float.is_(0), e2.numeric_value.is_(1)]),
        dup_pair({"numeric_float": 0, "numeric_value": 1}, lambda e2: [e2.text.is_("True")]),
        dup_pair({"text": "False"}, lambda e2: [e2.numeric_float.is_(0), e2.numeric_value.is_(0)]),
        dup_pair({"numeric_float": 0, "numeric_value": 0}, lambda e2: [e2.text.is_("False")]),
        dup_pair({"text": "True"}, lambda e2: [e2.numeric_float.is_(1), e2.numeric_order.is_(FLOAT_ONE)]),
        dup_pair({"numeric_float": 1, "numeric_order": FLOAT_ONE}, lambda e2: [e2.text.is_("True")]),
        dup_pair({"text": "False"}, lambda e2: [e2.numeric_float.is_(1), e2.numeric_order.is_(FLOAT_ZERO)]),
        dup_pair({"numeric_float": 1, "numeric_order": FLOAT_ZERO}, lambda e2: [e2.text.is_("False")]),
        dup_pair({"numeric_float": 0, "numeric_value": 1}, lambda e2: [e2.numeric_float.is_(1), e2.numeric_order.is_(FLOAT_ONE)]),
        dup_pair({"numeric_float": 1, "numeric_order": FLOAT_ONE}, lambda e2: [e2.numeric_float.is_(0), e2.numeric_value.is_(1)]),
        dup_pair({"numeric_float": 0, "numeric_value": 0}, lambda e2: [e2.numeric_float.is_(1), e2.numeric_order.is_(FLOAT_ZERO)]),
        dup_pair({"numeric_float": 1, "numeric_order": FLOAT_ZERO}, lambda e2: [e2.numeric_float.is_(0), e2.numeric_value.is_(0)]),
    ],
    suppress = suppress(["B033"]),
)
