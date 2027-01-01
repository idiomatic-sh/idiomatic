load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    idx = field("slice", ["list", "list-comp", "tuple", "joined-str", "template-str", "dict", "dict-comp", "set", "set-comp", "generator-exp", "lambda"])
    return select.ast("subscript").has(field("value", ["list", "list-comp", "tuple", "joined-str"]), idx).emit(idx)

def arm1():
    idx = field("slice", ["list", "list-comp", "tuple", "joined-str", "template-str", "dict", "dict-comp", "set", "set-comp", "generator-exp", "lambda"])
    return select.ast("subscript").has(field("value", "constant").has(child(["string-part", "bytes-part"])), idx).emit(idx)

def arm2(branch):
    idx = field("slice", "constant")
    base = select.ast("subscript").has(field("value", ["list", "list-comp", "tuple", "joined-str"]), idx)
    if branch == 0:
        return base.has(idx.numeric_float.is_(1)).emit(idx)
    elif branch == 1:
        return base.has(idx.numeric_digits.matches(r"[jJ]$")).emit(idx)
    else:
        return base.has(idx.text.is_(["None", "..."])).emit(idx)

def arm3():
    idx = field("slice", "constant")
    return select.ast("subscript").has(field("value", ["list", "list-comp", "tuple", "joined-str"]), idx.has(child(["string-part", "bytes-part"]))).emit(idx)

def arm4(branch):
    idx = field("slice", "constant")
    base = select.ast("subscript").has(field("value", "constant").has(child(["string-part", "bytes-part"])), idx)
    if branch == 0:
        return base.has(idx.numeric_float.is_(1)).emit(idx)
    elif branch == 1:
        return base.has(idx.numeric_digits.matches(r"[jJ]$")).emit(idx)
    else:
        return base.has(idx.text.is_(["None", "..."])).emit(idx)

def arm5():
    idx = field("slice", "constant")
    return select.ast("subscript").has(field("value", "constant").has(child(["string-part", "bytes-part"])), idx.has(child(["string-part", "bytes-part"]))).emit(idx)

def arm6():
    idx = field("lower", ["list", "list-comp", "tuple", "joined-str", "template-str", "dict", "dict-comp", "set", "set-comp", "slice", "generator-exp", "lambda"])
    return select.ast("subscript").has(field("value", ["list", "list-comp", "tuple", "joined-str"]), field("slice", "slice").has(idx)).emit(idx)

def arm7():
    idx = field("upper", ["list", "list-comp", "tuple", "joined-str", "template-str", "dict", "dict-comp", "set", "set-comp", "slice", "generator-exp", "lambda"])
    return select.ast("subscript").has(field("value", ["list", "list-comp", "tuple", "joined-str"]), field("slice", "slice").has(idx)).emit(idx)

def arm8():
    idx = field("step", ["list", "list-comp", "tuple", "joined-str", "template-str", "dict", "dict-comp", "set", "set-comp", "slice", "generator-exp", "lambda"])
    return select.ast("subscript").has(field("value", ["list", "list-comp", "tuple", "joined-str"]), field("slice", "slice").has(idx)).emit(idx)

def arm9():
    idx = field("lower", ["list", "list-comp", "tuple", "joined-str", "template-str", "dict", "dict-comp", "set", "set-comp", "slice", "generator-exp", "lambda"])
    return select.ast("subscript").has(field("value", "constant").has(child(["string-part", "bytes-part"])), field("slice", "slice").has(idx)).emit(idx)

def arm10():
    idx = field("upper", ["list", "list-comp", "tuple", "joined-str", "template-str", "dict", "dict-comp", "set", "set-comp", "slice", "generator-exp", "lambda"])
    return select.ast("subscript").has(field("value", "constant").has(child(["string-part", "bytes-part"])), field("slice", "slice").has(idx)).emit(idx)

def arm11():
    idx = field("step", ["list", "list-comp", "tuple", "joined-str", "template-str", "dict", "dict-comp", "set", "set-comp", "slice", "generator-exp", "lambda"])
    return select.ast("subscript").has(field("value", "constant").has(child(["string-part", "bytes-part"])), field("slice", "slice").has(idx)).emit(idx)

def arm12(branch):
    idx = field("lower", "constant")
    base = select.ast("subscript").has(field("value", ["list", "list-comp", "tuple", "joined-str"]), field("slice", "slice").has(idx))
    if branch == 0:
        return base.has(idx.numeric_float.is_(1)).emit(idx)
    elif branch == 1:
        return base.has(idx.numeric_digits.matches(r"[jJ]$")).emit(idx)
    else:
        return base.has(idx.text.is_("...")).emit(idx)

def arm13(branch):
    idx = field("upper", "constant")
    base = select.ast("subscript").has(field("value", ["list", "list-comp", "tuple", "joined-str"]), field("slice", "slice").has(idx))
    if branch == 0:
        return base.has(idx.numeric_float.is_(1)).emit(idx)
    elif branch == 1:
        return base.has(idx.numeric_digits.matches(r"[jJ]$")).emit(idx)
    else:
        return base.has(idx.text.is_("...")).emit(idx)

def arm14(branch):
    idx = field("step", "constant")
    base = select.ast("subscript").has(field("value", ["list", "list-comp", "tuple", "joined-str"]), field("slice", "slice").has(idx))
    if branch == 0:
        return base.has(idx.numeric_float.is_(1)).emit(idx)
    elif branch == 1:
        return base.has(idx.numeric_digits.matches(r"[jJ]$")).emit(idx)
    else:
        return base.has(idx.text.is_("...")).emit(idx)

def arm15():
    idx = field("lower", "constant")
    return select.ast("subscript").has(field("value", ["list", "list-comp", "tuple", "joined-str"]), field("slice", "slice").has(idx.has(child(["string-part", "bytes-part"])))).emit(idx)

def arm16():
    idx = field("upper", "constant")
    return select.ast("subscript").has(field("value", ["list", "list-comp", "tuple", "joined-str"]), field("slice", "slice").has(idx.has(child(["string-part", "bytes-part"])))).emit(idx)

def arm17():
    idx = field("step", "constant")
    return select.ast("subscript").has(field("value", ["list", "list-comp", "tuple", "joined-str"]), field("slice", "slice").has(idx.has(child(["string-part", "bytes-part"])))).emit(idx)

def arm18(branch):
    idx = field("lower", "constant")
    base = select.ast("subscript").has(field("value", "constant").has(child(["string-part", "bytes-part"])), field("slice", "slice").has(idx))
    if branch == 0:
        return base.has(idx.numeric_float.is_(1)).emit(idx)
    elif branch == 1:
        return base.has(idx.numeric_digits.matches(r"[jJ]$")).emit(idx)
    else:
        return base.has(idx.text.is_("...")).emit(idx)

def arm19(branch):
    idx = field("upper", "constant")
    base = select.ast("subscript").has(field("value", "constant").has(child(["string-part", "bytes-part"])), field("slice", "slice").has(idx))
    if branch == 0:
        return base.has(idx.numeric_float.is_(1)).emit(idx)
    elif branch == 1:
        return base.has(idx.numeric_digits.matches(r"[jJ]$")).emit(idx)
    else:
        return base.has(idx.text.is_("...")).emit(idx)

def arm20(branch):
    idx = field("step", "constant")
    base = select.ast("subscript").has(field("value", "constant").has(child(["string-part", "bytes-part"])), field("slice", "slice").has(idx))
    if branch == 0:
        return base.has(idx.numeric_float.is_(1)).emit(idx)
    elif branch == 1:
        return base.has(idx.numeric_digits.matches(r"[jJ]$")).emit(idx)
    else:
        return base.has(idx.text.is_("...")).emit(idx)

def arm21():
    idx = field("lower", "constant")
    return select.ast("subscript").has(field("value", "constant").has(child(["string-part", "bytes-part"])), field("slice", "slice").has(idx.has(child(["string-part", "bytes-part"])))).emit(idx)

def arm22():
    idx = field("upper", "constant")
    return select.ast("subscript").has(field("value", "constant").has(child(["string-part", "bytes-part"])), field("slice", "slice").has(idx.has(child(["string-part", "bytes-part"])))).emit(idx)

def arm23():
    idx = field("step", "constant")
    return select.ast("subscript").has(field("value", "constant").has(child(["string-part", "bytes-part"])), field("slice", "slice").has(idx.has(child(["string-part", "bytes-part"])))).emit(idx)

QUERY = query(
    [arm0(), arm1()] + [arm2(branch) for branch in range(3)] + [arm3()] + [arm4(branch) for branch in range(3)] + [arm5(), arm6(), arm7(), arm8(), arm9(), arm10(), arm11()] + [arm12(branch) for branch in range(3)] + [arm13(branch) for branch in range(3)] + [arm14(branch) for branch in range(3)] + [arm15(), arm16(), arm17()] + [arm18(branch) for branch in range(3)] + [arm19(branch) for branch in range(3)] + [arm20(branch) for branch in range(3)] + [arm21(), arm22(), arm23()],
    suppress = suppress(["RUF016"]),
)
