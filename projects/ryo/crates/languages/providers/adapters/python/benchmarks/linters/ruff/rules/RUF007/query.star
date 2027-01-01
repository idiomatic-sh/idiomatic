load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"], qualified_name = "builtins.zip")
    first = contains("name", outside = "call")
    v2 = field("value", "name")
    lo2 = field("lower", "constant")
    return select.ast("call").has(f, first.has(before("subscript").has(v2, field("slice", "slice").has(lo2).no(field("step"))), parent("call-arguments")).no(after()).count(before(not_("keyword")), 1)).has(first.static_name.is_(v2.static_name), lo2.numeric_float.is_(0), lo2.numeric_value.is_(1)).emit(f)

def arm1():
    f = field("func", ["name", "attribute"], qualified_name = "builtins.zip")
    first = contains("name", outside = "call")
    v2 = field("value", "name")
    lo2 = field("lower", "constant")
    st2 = field("step", "constant")
    return select.ast("call").has(f, first.has(before("subscript").has(v2, field("slice", "slice").has(lo2, st2)), parent("call-arguments")).no(after()).count(before(not_("keyword")), 1)).has(first.static_name.is_(v2.static_name), lo2.numeric_float.is_(0), lo2.numeric_value.is_(1), st2.numeric_float.is_(0), st2.numeric_value.is_(1)).emit(f)

def arm2():
    f = field("func", ["name", "attribute"], qualified_name = "builtins.zip")
    v1 = field("value", "name")
    v2 = field("value", "name")
    lo2 = field("lower", "constant")
    return select.ast("call").has(f, contains("subscript", outside = "call").has(v1, field("slice", "slice").no(field("lower"), field("step")), before("subscript").has(v2, field("slice", "slice").has(lo2).no(field("step"))), parent("call-arguments")).no(after()).count(before(not_("keyword")), 1)).has(v1.static_name.is_(v2.static_name), lo2.numeric_float.is_(0), lo2.numeric_value.is_(1)).emit(f)

def arm3():
    f = field("func", ["name", "attribute"], qualified_name = "builtins.zip")
    v1 = field("value", "name")
    lo1 = field("lower", "constant")
    v2 = field("value", "name")
    lo2 = field("lower", "constant")
    return select.ast("call").has(f, contains("subscript", outside = "call").has(v1, field("slice", "slice").has(lo1).no(field("step")), before("subscript").has(v2, field("slice", "slice").has(lo2).no(field("step"))), parent("call-arguments")).no(after()).count(before(not_("keyword")), 1)).has(v1.static_name.is_(v2.static_name), lo1.numeric_float.is_(0), lo2.numeric_float.is_(0), lo2.numeric_value.is_((lo1.numeric_value + 1))).emit(f)

def arm4():
    f = field("func", ["name", "attribute"], qualified_name = "builtins.zip")
    v1 = field("value", "name")
    lo1 = field("lower", "constant")
    st1 = field("step", "constant")
    v2 = field("value", "name")
    lo2 = field("lower", "constant")
    return select.ast("call").has(f, contains("subscript", outside = "call").has(v1, field("slice", "slice").has(lo1, st1), before("subscript").has(v2, field("slice", "slice").has(lo2).no(field("step"))), parent("call-arguments")).no(after()).count(before(not_("keyword")), 1)).has(v1.static_name.is_(v2.static_name), lo1.numeric_float.is_(0), lo2.numeric_float.is_(0), st1.numeric_float.is_(0), st1.numeric_value.is_(1), lo2.numeric_value.is_((lo1.numeric_value + 1))).emit(f)

def arm5():
    f = field("func", ["name", "attribute"], qualified_name = "builtins.zip")
    v1 = field("value", "name")
    lo1 = field("lower", "constant")
    v2 = field("value", "name")
    lo2 = field("lower", "constant")
    st2 = field("step", "constant")
    return select.ast("call").has(f, contains("subscript", outside = "call").has(v1, field("slice", "slice").has(lo1).no(field("step")), before("subscript").has(v2, field("slice", "slice").has(lo2, st2)), parent("call-arguments")).no(after()).count(before(not_("keyword")), 1)).has(v1.static_name.is_(v2.static_name), lo1.numeric_float.is_(0), lo2.numeric_float.is_(0), st2.numeric_float.is_(0), st2.numeric_value.is_(1), lo2.numeric_value.is_((lo1.numeric_value + 1))).emit(f)

def arm6():
    f = field("func", ["name", "attribute"], qualified_name = "builtins.zip")
    v1 = field("value", "name")
    lo1 = field("lower", "constant")
    st1 = field("step", "constant")
    v2 = field("value", "name")
    lo2 = field("lower", "constant")
    st2 = field("step", "constant")
    return select.ast("call").has(f, contains("subscript", outside = "call").has(v1, field("slice", "slice").has(lo1, st1), before("subscript").has(v2, field("slice", "slice").has(lo2, st2)), parent("call-arguments")).no(after()).count(before(not_("keyword")), 1)).has(v1.static_name.is_(v2.static_name), lo1.numeric_float.is_(0), lo2.numeric_float.is_(0), st1.numeric_float.is_(0), st1.numeric_value.is_(1), st2.numeric_float.is_(0), st2.numeric_value.is_(1), lo2.numeric_value.is_((lo1.numeric_value + 1))).emit(f)

def arm7(branch):
    f = field("func", ["name", "attribute"], qualified_name = "builtins.zip")
    v1 = field("value", "name")
    lo1 = field("lower", "constant")
    v2 = field("value", "name")
    lo2 = field("lower", "constant")
    base = select.ast("call").has(f, contains("subscript", outside = "call").has(v1, field("slice", "slice").has(lo1).no(field("step")), before("subscript").has(v2, field("slice", "slice").has(lo2).no(field("step"))), parent("call-arguments")).no(after()).count(before(not_("keyword")), 1)).has(v1.static_name.is_(v2.static_name), lo1.numeric_float.is_(0), lo2.numeric_float.is_(0), lo1.numeric_radix.is_(10), lo2.numeric_radix.is_(10))
    if branch == 0:
        return base.has(lo1.numeric_digits.ends_with("0"), lo2.numeric_digits.ends_with("1"), strip_suffix(lo1.numeric_digits, "0").is_(strip_suffix(lo2.numeric_digits, "1"))).emit(f)
    elif branch == 1:
        return base.has(lo1.numeric_digits.ends_with("1"), lo2.numeric_digits.ends_with("2"), strip_suffix(lo1.numeric_digits, "1").is_(strip_suffix(lo2.numeric_digits, "2"))).emit(f)
    elif branch == 2:
        return base.has(lo1.numeric_digits.ends_with("2"), lo2.numeric_digits.ends_with("3"), strip_suffix(lo1.numeric_digits, "2").is_(strip_suffix(lo2.numeric_digits, "3"))).emit(f)
    elif branch == 3:
        return base.has(lo1.numeric_digits.ends_with("3"), lo2.numeric_digits.ends_with("4"), strip_suffix(lo1.numeric_digits, "3").is_(strip_suffix(lo2.numeric_digits, "4"))).emit(f)
    elif branch == 4:
        return base.has(lo1.numeric_digits.ends_with("4"), lo2.numeric_digits.ends_with("5"), strip_suffix(lo1.numeric_digits, "4").is_(strip_suffix(lo2.numeric_digits, "5"))).emit(f)
    elif branch == 5:
        return base.has(lo1.numeric_digits.ends_with("5"), lo2.numeric_digits.ends_with("6"), strip_suffix(lo1.numeric_digits, "5").is_(strip_suffix(lo2.numeric_digits, "6"))).emit(f)
    elif branch == 6:
        return base.has(lo1.numeric_digits.ends_with("6"), lo2.numeric_digits.ends_with("7"), strip_suffix(lo1.numeric_digits, "6").is_(strip_suffix(lo2.numeric_digits, "7"))).emit(f)
    elif branch == 7:
        return base.has(lo1.numeric_digits.ends_with("7"), lo2.numeric_digits.ends_with("8"), strip_suffix(lo1.numeric_digits, "7").is_(strip_suffix(lo2.numeric_digits, "8"))).emit(f)
    else:
        return base.has(lo1.numeric_digits.ends_with("8"), lo2.numeric_digits.ends_with("9"), strip_suffix(lo1.numeric_digits, "8").is_(strip_suffix(lo2.numeric_digits, "9"))).emit(f)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3(), arm4(), arm5(), arm6()] + [arm7(branch) for branch in range(9)],
    suppress = suppress(["RUF007"]),
)
