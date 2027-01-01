load("python/ruff/noqa-directives.star", "suppress")

ENUM_BASES = ["enum.Enum", "enum.IntEnum", "enum.StrEnum", "enum.Flag", "enum.IntFlag", "enum.ReprEnum", "enum.CheckEnum"]
PYI_RE = r"\.pyi$"

def scope_branch(base, a, t, v, branch):
    if branch == 0:
        return base.has(a.scope_id.is_(0), t.static_name.is_(not_("__all__"))).emit(v)
    return base.has(a.scope_id.is_(gt(0)), t.static_name.is_(not_(["__slots__", "__match_args__"]))).emit(v)

def arm0(branch):
    a = select.glob("**", path_matches = PYI_RE).ast("assign")
    t = field("targets", "name")
    v = field("value", "constant")
    base = a.has(t.first(), v.first()).count(field("targets"), 1).has(v.text.is_(not_(["None", "..."])))
    return scope_branch(base, a, t, v, branch)

def arm1(branch):
    a = select.glob("**", path_matches = PYI_RE).ast("assign")
    t = field("targets", "name")
    v = field("value", "unary-op")
    op = field("operand", "constant")
    base = a.has(t.first(), v.has(op).first()).count(field("targets"), 1).has(v.op.is_("-"), op.text.is_(not_(["True", "False", "None", "..."])))
    return scope_branch(base, a, t, v, branch)

def arm2(branch):
    a = select.glob("**", path_matches = PYI_RE).ast("assign")
    t = field("targets", "name")
    v = field("value", "unary-op")
    op = field("operand", ["name", "attribute"])
    base = a.has(t.first(), v.has(op).first()).count(field("targets"), 1).has(v.op.is_("-"), op.qualified_name.is_(["math.inf", "math.e", "math.pi", "math.tau"]))
    return scope_branch(base, a, t, v, branch)

def arm3(branch):
    a = select.glob("**", path_matches = PYI_RE).ast("assign")
    t = field("targets", "name")
    v = field("value", "bin-op")
    l = field("left", "constant")
    r = field("right", "constant").has(child("number", matches = r"[jJ]$"))
    base = a.has(t.first(), v.has(l, r).first()).count(field("targets"), 1).has(v.op.is_(["+", "-"]), (l.end - l.start).is_(le(10)))
    return scope_branch(base, a, t, v, branch)

def arm4(branch):
    a = select.glob("**", path_matches = PYI_RE).ast("assign")
    t = field("targets", "name")
    v = field("value", "bin-op")
    u = field("left", "unary-op")
    l = field("operand", "constant")
    rt = field("right", "constant").has(child("number", matches = r"[jJ]$"))
    base = a.has(t.first(), v.has(u.has(l), rt).first()).count(field("targets"), 1).has(v.op.is_(["+", "-"]), u.op.is_("-"), (l.end - l.start).is_(le(10)))
    return scope_branch(base, a, t, v, branch)

def arm5(branch):
    a = select.glob("**", path_matches = PYI_RE).ast("assign")
    t = field("targets", "name")
    v = field("value", ["list", "tuple", "set"])
    base = a.has(t.first(), v.no(field("elts", not_("constant")), field("elts").count(after(), 10)).first()).count(field("targets"), 1)
    return scope_branch(base, a, t, v, branch)

def arm6(branch):
    a = select.glob("**", path_matches = PYI_RE).ast("assign")
    t = field("targets", "name")
    v = field("value", "dict")
    base = a.has(t.first(), v.no(field("keys", not_("constant")), field("values", not_("constant")), field("values").count(after(), 10)).first()).count(field("targets"), 1)
    return scope_branch(base, a, t, v, branch)

def arm7():
    v = field("value")
    return select.ast("assign").has(v.first(), ancestor(["function-def", "async-function-def", "lambda"])).emit(v)

def arm8():
    v = field("value")
    return select.ast("class-def").has(
        child("call-arguments").has(child(["name", "attribute"], qualified_name = ENUM_BASES)).first(),
        field("body", "assign").has(v.first()),
    ).emit(v)

def arm9():
    v = field("value")
    return select.ast("class-def").has(
        child("call-arguments").has(child("subscript").has(field("value", ["name", "attribute"], qualified_name = ENUM_BASES).first())).first(),
        field("body", "assign").has(v.first()),
    ).emit(v)

def arm10():
    v = field("value")
    cls = select.ast("class-def")
    base_cls = declaration("class-def")
    return cls.has(
        child("call-arguments").has(child("name").has(base_cls.has(child("call-arguments").has(child(["name", "attribute"], qualified_name = ENUM_BASES)).first()))).first(),
        field("body", "assign").has(v.first()),
    ).has(base_cls.start.is_(lt(cls.start))).emit(v)

def arm11():
    v = field("value")
    cls = select.ast("class-def")
    base_cls = declaration("class-def")
    bref2 = child("name")
    return cls.has(
        child("call-arguments").has(
            child("name").has(
                base_cls.has(
                    child("call-arguments").has(bref2).first(),
                    parent("module").has(
                        field("body", "class-def").has(
                            field("name", "identifier", text = bref2.text),
                            child("call-arguments").has(child(["name", "attribute"], qualified_name = ENUM_BASES)).first(),
                        ).first(),
                    ),
                ),
            ),
        ).first(),
        field("body", "assign").has(v.first()),
    ).has(base_cls.start.is_(lt(cls.start))).emit(v)

def arm12():
    v = field("value")
    aname = field("attr", "identifier")
    return select.ast("class-def").has(
        child("call-arguments").has(
            child("attribute").has(
                aname,
                field("value", "name").has(
                    declaration("class-def").has(
                        field("body", "class-def", binding_writes = 0).has(
                            field("name", "identifier", text = aname.text),
                            child("call-arguments").has(child(["name", "attribute"], qualified_name = ENUM_BASES)).first(),
                        ).first(),
                    ),
                ).first(),
            ),
        ).first(),
        field("body", "assign").has(v.first()),
    ).emit(v)

def arm13():
    v = field("value")
    mid = field("attr", "identifier")
    aname = field("attr", "identifier")
    return select.ast("class-def").has(
        child("call-arguments").has(
            child("attribute").has(
                aname,
                field("value", "attribute").has(
                    mid,
                    field("value", "name").has(
                        declaration("class-def").has(
                            field("body", "class-def").has(
                                field("name", "identifier", text = mid.text),
                                field("body", "class-def", binding_writes = 0).has(
                                    field("name", "identifier", text = aname.text),
                                    child("call-arguments").has(child(["name", "attribute"], qualified_name = ENUM_BASES)).first(),
                                ).first(),
                            ).first(),
                        ),
                    ).first(),
                ).first(),
            ),
        ).first(),
        field("body", "assign").has(v.first()),
    ).emit(v)

QUERY = query(
    [arm0(b) for b in range(2)] + [arm1(b) for b in range(2)] + [arm2(b) for b in range(2)] + [arm3(b) for b in range(2)] + [arm4(b) for b in range(2)] + [arm5(b) for b in range(2)] + [arm6(b) for b in range(2)],
    unless = [arm7(), arm8(), arm9(), arm10(), arm11(), arm12(), arm13()],
    suppress = suppress(["PYI052"]),
)
