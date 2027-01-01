load("python/ruff/noqa-directives.star", "suppress")

DICT_TYPES = ["builtins.dict", "typing.Dict"]

def arm0():
    k1 = field("left")
    d1 = field("comparators", "name")
    t1 = field("targets")
    d2 = field("value", "name")
    k2 = field("slice")
    t2 = field("targets")
    return select.ast("if").has(field("test", "compare").has(child("name-token", text = "in"), k1, d1.has(declaration("name").has(parent("assign").has(field("value", ["dict", "dict-comp"]).first())))).no(child("name-token", text = "not")).count(field("comparators"), 1), field("body", "assign").has(t1.first(), field("value", "subscript").has(d2.first(), k2).first()).count(field("targets"), 1).first(), field("orelse", "elif-else-clause", starts_with = "else").has(field("body", "assign").has(t2.first()).count(field("targets"), 1).first()).no(after("elif-else-clause"), before("elif-else-clause")).count(field("body"), 1).first()).count(field("body"), 1).has(d1.binding_id.is_(d2.binding_id), t1.expression_key.is_(t2.expression_key), k1.expression_key.is_(k2.expression_key))

def arm1():
    k1 = field("left")
    d1 = field("comparators", "name")
    t1 = field("targets")
    d2 = field("value", "name")
    k2 = field("slice")
    t2 = field("targets")
    return select.ast("if").has(field("test", "compare").has(child("name-token", text = "in"), k1, d1.has(declaration("name").has(parent("assign").has(field("value", "call").has(field("func", ["name", "attribute"], qualified_name = "builtins.dict")).first())))).no(child("name-token", text = "not")).count(field("comparators"), 1), field("body", "assign").has(t1.first(), field("value", "subscript").has(d2.first(), k2).first()).count(field("targets"), 1).first(), field("orelse", "elif-else-clause", starts_with = "else").has(field("body", "assign").has(t2.first()).count(field("targets"), 1).first()).no(after("elif-else-clause"), before("elif-else-clause")).count(field("body"), 1).first()).count(field("body"), 1).has(d1.binding_id.is_(d2.binding_id), t1.expression_key.is_(t2.expression_key), k1.expression_key.is_(k2.expression_key))

def arm2():
    k1 = field("left")
    d1 = field("comparators", "name")
    t1 = field("targets")
    d2 = field("value", "name")
    k2 = field("slice")
    t2 = field("targets")
    return select.ast("if").has(field("test", "compare").has(child("name-token", text = "in"), k1, d1.has(declaration("name").has(parent("ann-assign").has(field("annotation", ["name", "attribute"], qualified_name = DICT_TYPES))))).no(child("name-token", text = "not")).count(field("comparators"), 1), field("body", "assign").has(t1.first(), field("value", "subscript").has(d2.first(), k2).first()).count(field("targets"), 1).first(), field("orelse", "elif-else-clause", starts_with = "else").has(field("body", "assign").has(t2.first()).count(field("targets"), 1).first()).no(after("elif-else-clause"), before("elif-else-clause")).count(field("body"), 1).first()).count(field("body"), 1).has(d1.binding_id.is_(d2.binding_id), t1.expression_key.is_(t2.expression_key), k1.expression_key.is_(k2.expression_key))

def arm3():
    k1 = field("left")
    d1 = field("comparators", "name")
    t1 = field("targets")
    d2 = field("value", "name")
    k2 = field("slice")
    t2 = field("targets")
    return select.ast("if").has(field("test", "compare").has(child("name-token", text = "in"), k1, d1.has(declaration("name").has(parent("ann-assign").has(field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = DICT_TYPES).first()))))).no(child("name-token", text = "not")).count(field("comparators"), 1), field("body", "assign").has(t1.first(), field("value", "subscript").has(d2.first(), k2).first()).count(field("targets"), 1).first(), field("orelse", "elif-else-clause", starts_with = "else").has(field("body", "assign").has(t2.first()).count(field("targets"), 1).first()).no(after("elif-else-clause"), before("elif-else-clause")).count(field("body"), 1).first()).count(field("body"), 1).has(d1.binding_id.is_(d2.binding_id), t1.expression_key.is_(t2.expression_key), k1.expression_key.is_(k2.expression_key))

def arm4():
    k1 = field("left")
    d1 = field("comparators", "name")
    t1 = field("targets")
    d2 = field("value", "name")
    k2 = field("slice")
    t2 = field("targets")
    return select.ast("if").has(field("test", "compare").has(child("name-token", text = "in"), k1, d1.has(declaration("arg").has(field("annotation", ["name", "attribute"], qualified_name = DICT_TYPES)))).no(child("name-token", text = "not")).count(field("comparators"), 1), field("body", "assign").has(t1.first(), field("value", "subscript").has(d2.first(), k2).first()).count(field("targets"), 1).first(), field("orelse", "elif-else-clause", starts_with = "else").has(field("body", "assign").has(t2.first()).count(field("targets"), 1).first()).no(after("elif-else-clause"), before("elif-else-clause")).count(field("body"), 1).first()).count(field("body"), 1).has(d1.binding_id.is_(d2.binding_id), t1.expression_key.is_(t2.expression_key), k1.expression_key.is_(k2.expression_key))

def arm5():
    k1 = field("left")
    d1 = field("comparators", "name")
    t1 = field("targets")
    el = field("orelse", "elif-else-clause", starts_with = "else")
    a2 = contains("assign")
    t2 = field("targets")
    d2 = field("value", "name")
    k2 = field("slice")
    return select.ast("if").has(field("test", "compare").has(child("name-token", text = "in").first(), child("name-token", text = "not").first(), k1, d1.has(declaration("name").has(parent("assign").has(field("value", ["dict", "dict-comp"]).first()))).first()).count(field("comparators"), 1), field("body", "assign").has(t1.first()).count(field("targets"), 1).first(), el.no(after("elif-else-clause"), before("elif-else-clause")).first(), a2.has(t2.first(), field("value", "subscript").has(d2.first(), k2).first(), parent("elif-else-clause")).no(after(), before()).count(field("targets"), 1)).count(field("body"), 1).has(d1.binding_id.is_(d2.binding_id), a2.start.is_(ge(el.start)), a2.end.is_(le(el.end)), t1.expression_key.is_(t2.expression_key), k1.expression_key.is_(k2.expression_key))

def arm6(branch):
    k1 = field("left")
    d1 = field("comparators", "name")
    t1 = field("targets")
    dv = field("value")
    base = select.ast("if").has(field("test", "compare").has(child("name-token", text = "in"), k1, d1.first()).no(child("name-token", text = "not")), field("body", "assign").has(t1.first()).first(), contains("assign").has(dv.first(), parent("elif-else-clause")))
    if branch == 0:
        return base.has(dv.expression_pure.is_(0))
    else:
        return base.has((((((t1.end - t1.start) + (d1.end - d1.start)) + (k1.end - k1.start)) + char_len(dv.text)) + 11).is_(gt(88)))

def arm7():
    k1 = field("left")
    d1 = field("comparators", "name")
    t1 = field("targets")
    dv = field("value", "constant")
    return select.ast("if").has(field("test", "compare").has(child("name-token", text = "in"), k1, d1.first()).no(child("name-token", text = "not")), field("body", "assign").has(t1.first()).first(), contains("assign").has(dv.has(child("string-part")).first(), parent("elif-else-clause"))).has(((((((t1.end - t1.start) + (d1.end - d1.start)) + (k1.end - k1.start)) + char_len(dv.text)) + count_matches(dv.string_decoded, r"[\x{10000}-\x{10FFFF}]")) + 11).is_(gt(88)))

def arm8(branch):
    k1 = field("left")
    d1 = field("comparators", "name")
    t1 = field("targets")
    dv = field("value")
    base = select.ast("if").has(field("test", "compare").has(child("name-token", text = "in").first(), child("name-token", text = "not").first(), k1, d1.first()), field("body", "assign").has(t1.first(), dv.first()).first())
    if branch == 0:
        return base.has(dv.expression_pure.is_(0))
    else:
        return base.has((((((t1.end - t1.start) + (d1.end - d1.start)) + (k1.end - k1.start)) + char_len(dv.text)) + 11).is_(gt(88)))

def arm9():
    k1 = field("left")
    d1 = field("comparators", "name")
    t1 = field("targets")
    dv = field("value", "constant")
    return select.ast("if").has(field("test", "compare").has(child("name-token", text = "in").first(), child("name-token", text = "not").first(), k1, d1.first()), field("body", "assign").has(t1.first(), dv.has(child("string-part")).first()).first()).has(((((((t1.end - t1.start) + (d1.end - d1.start)) + (k1.end - k1.start)) + char_len(dv.text)) + count_matches(dv.string_decoded, r"[\x{10000}-\x{10FFFF}]")) + 11).is_(gt(88)))

def arm10():
    k1 = field("left")
    d1 = field("comparators", "name")
    d2 = field("value", "name")
    k2 = field("slice")
    dv = field("orelse", not_(["bin-op", "subscript"]))
    return select.ast("if-exp").has(field("test", "compare").has(child("name-token", text = "in"), k1, d1.first()).no(child("name-token", text = "not")).count(field("comparators"), 1), field("body", "subscript").has(d2.first(), k2).first(), dv.first()).has(d1.static_name.is_(d2.static_name), k1.expression_key.is_(k2.expression_key), dv.expression_pure.is_(1))

def arm11():
    k1 = field("left")
    d1 = field("comparators", "name")
    dv = field("body", not_(["bin-op", "subscript"]))
    d2 = field("value", "name")
    k2 = field("slice")
    return select.ast("if-exp").has(field("test", "compare").has(child("name-token", text = "in").first(), child("name-token", text = "not").first(), k1, d1.first()).count(field("comparators"), 1), dv.first(), field("orelse", "subscript").has(d2.first(), k2).first()).has(d1.static_name.is_(d2.static_name), k1.expression_key.is_(k2.expression_key), dv.expression_pure.is_(1))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm10(),
        arm11(),
    ],
    unless = [arm6(branch) for branch in range(2)] + [arm7(), select.ast("if").has(field("test", "compare").has(child("name-token", text = "in")).no(child("name-token", text = "not")), contains("assign").has(field("value", ["bin-op", "subscript"]).first(), parent("elif-else-clause")))] + [arm8(branch) for branch in range(2)] + [arm9(), select.ast("if").has(field("test", "compare").has(child("name-token", text = "in").first(), child("name-token", text = "not").first()), field("body", "assign").has(field("value", ["bin-op", "subscript"]).first()))],
    suppress = suppress(["SIM401"]),
)
