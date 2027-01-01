def arm0(branch):
    n = select.ast("int-number", matches = r"^(?:[0-9][0-9_]*|0x[0-9a-fA-F_]*)_8$")
    base = n.no(ancestor(["attr", "macro-rules", "macro-def"]))
    if branch == 0:
        return base.has(n.numeric_radix.is_(10), n.numeric_value.is_(le(2558)))
    else:
        return base.has(n.numeric_radix.is_(16), n.numeric_value.is_(le(4088)))

def arm1(branch):
    n = select.ast("int-number", matches = r"^(?:[0-9][0-9_]*|0x[0-9a-fA-F_]*|0o[0-7_]*)_16$")
    base = n.no(ancestor(["attr", "macro-rules", "macro-def"]))
    if branch == 0:
        return base.has(n.numeric_radix.is_(10), n.numeric_value.is_(le(6553516)))
    elif branch == 1:
        return base.has(n.numeric_radix.is_(16), n.numeric_value.is_(le(16776982)))
    else:
        return base.has(n.numeric_radix.is_(8), n.numeric_value.is_(le(4194254)))

def arm2(branch):
    n = select.ast("int-number", matches = r"^(?:[0-9][0-9_]*|0x[0-9a-fA-F_]*|0o[0-7_]*)_32$")
    base = n.no(ancestor(["attr", "macro-rules", "macro-def"]))
    if branch == 0:
        return base.has(n.numeric_radix.is_(10), n.numeric_value.is_(le(429496729532)))
    elif branch == 1:
        return base.has(n.numeric_radix.is_(16), n.numeric_value.is_(le(1099511627570)))
    else:
        return base.has(n.numeric_radix.is_(8), n.numeric_value.is_(le(274877906906)))

def arm3(branch):
    n = select.ast("int-number", matches = r"^(?:[0-9][0-9_]*|0x[0-9a-fA-F_]*|0o[0-7_]*)_64$")
    base = n.no(ancestor(["attr", "macro-rules", "macro-def"]))
    if branch == 0:
        return base.has(n.numeric_radix.is_(10), n.numeric_order.is_(le("i10000000000000063ffffffffffffff9c")))
    elif branch == 1:
        return base.has(n.numeric_radix.is_(16), n.numeric_digits.matches(r"^[_0]*(?:[0-9a-fA-F]_*){1,16}_64$"))
    else:
        return base.has(n.numeric_radix.is_(8), n.numeric_digits.matches(r"^(?:[_0]*(?:[0-7]_*){1,21}|[_0]*1_*(?:[0-7]_*){21})_64$"))

QUERY = query(
    [arm0(branch) for branch in range(2)] + [arm1(branch) for branch in range(3)] + [arm2(branch) for branch in range(3)] + [arm3(branch) for branch in range(3)] + [select.ast("float-number", matches = r"[eE][+-]?[0-9_]*_(?:32|64)$").no(ancestor(["attr", "macro-rules", "macro-def"]))],
    suppress = suppress_scoped("clippy::mistyped_literal_suffixes,clippy::correctness,clippy::all"),
)
