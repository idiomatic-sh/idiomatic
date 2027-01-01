load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    idx = field("slice", "constant")
    return select.ast("subscript").has(field("value", ["list", "tuple"]).no(field("elts")), idx).has(idx.numeric_float.is_(0), idx.text.is_(not_(["True", "False"]))).emit(idx)

def arm1():
    u = field("slice", "unary-op")
    idx = field("operand", "constant")
    return select.ast("subscript").has(field("value", ["list", "tuple"]).no(field("elts")), u.has(idx)).has(u.op.is_("-"), idx.numeric_float.is_(0), idx.text.is_(not_(["True", "False"]))).emit(u)

def arm2():
    idx = field("slice", "constant")
    return select.ast("subscript").has(field("value", ["list", "tuple"]).no(field("elts", "starred")).count(field("elts"), 1), idx).has(idx.numeric_float.is_(0), idx.text.is_(not_(["True", "False"])), idx.numeric_order.is_(ge("i100000000000000000000000000000001"))).emit(idx)

def arm3():
    u = field("slice", "unary-op")
    idx = field("operand", "constant")
    return select.ast("subscript").has(field("value", ["list", "tuple"]).no(field("elts", "starred")).count(field("elts"), 1), u.has(idx)).has(u.op.is_("-"), idx.numeric_float.is_(0), idx.text.is_(not_(["True", "False"])), idx.numeric_order.is_(gt("i100000000000000000000000000000001"))).emit(u)

def arm4():
    idx = field("slice", "constant")
    return select.ast("subscript").has(field("value", ["list", "tuple"]).no(field("elts", "starred")).count(field("elts"), 2), idx).has(idx.numeric_float.is_(0), idx.text.is_(not_(["True", "False"])), idx.numeric_order.is_(ge("i100000000000000000000000000000002"))).emit(idx)

def arm5():
    u = field("slice", "unary-op")
    idx = field("operand", "constant")
    return select.ast("subscript").has(field("value", ["list", "tuple"]).no(field("elts", "starred")).count(field("elts"), 2), u.has(idx)).has(u.op.is_("-"), idx.numeric_float.is_(0), idx.text.is_(not_(["True", "False"])), idx.numeric_order.is_(gt("i100000000000000000000000000000002"))).emit(u)

def arm6():
    idx = field("slice", "constant")
    return select.ast("subscript").has(field("value", ["list", "tuple"]).no(field("elts", "starred")).count(field("elts"), 3), idx).has(idx.numeric_float.is_(0), idx.text.is_(not_(["True", "False"])), idx.numeric_order.is_(ge("i100000000000000000000000000000003"))).emit(idx)

def arm7():
    u = field("slice", "unary-op")
    idx = field("operand", "constant")
    return select.ast("subscript").has(field("value", ["list", "tuple"]).no(field("elts", "starred")).count(field("elts"), 3), u.has(idx)).has(u.op.is_("-"), idx.numeric_float.is_(0), idx.text.is_(not_(["True", "False"])), idx.numeric_order.is_(gt("i100000000000000000000000000000003"))).emit(u)

def arm8():
    idx = field("slice", "constant")
    return select.ast("subscript").has(field("value", ["list", "tuple"]).no(field("elts", "starred")).count(field("elts"), 4), idx).has(idx.numeric_float.is_(0), idx.text.is_(not_(["True", "False"])), idx.numeric_order.is_(ge("i100000000000000000000000000000004"))).emit(idx)

def arm9():
    u = field("slice", "unary-op")
    idx = field("operand", "constant")
    return select.ast("subscript").has(field("value", ["list", "tuple"]).no(field("elts", "starred")).count(field("elts"), 4), u.has(idx)).has(u.op.is_("-"), idx.numeric_float.is_(0), idx.text.is_(not_(["True", "False"])), idx.numeric_order.is_(gt("i100000000000000000000000000000004"))).emit(u)

def arm10():
    idx = field("slice", "constant")
    return select.ast("subscript").has(field("value", ["list", "tuple"]).no(field("elts", "starred")).count(field("elts"), 5), idx).has(idx.numeric_float.is_(0), idx.text.is_(not_(["True", "False"])), idx.numeric_order.is_(ge("i100000000000000000000000000000005"))).emit(idx)

def arm11():
    u = field("slice", "unary-op")
    idx = field("operand", "constant")
    return select.ast("subscript").has(field("value", ["list", "tuple"]).no(field("elts", "starred")).count(field("elts"), 5), u.has(idx)).has(u.op.is_("-"), idx.numeric_float.is_(0), idx.text.is_(not_(["True", "False"])), idx.numeric_order.is_(gt("i100000000000000000000000000000005"))).emit(u)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
        arm7(),
        arm8(),
        arm9(),
        arm10(),
        arm11(),
    ],
    suppress = suppress(["PLE0643"]),
)
