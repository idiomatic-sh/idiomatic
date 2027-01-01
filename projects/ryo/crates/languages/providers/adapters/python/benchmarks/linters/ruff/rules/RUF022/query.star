load("python/ruff/noqa-directives.star", "suppress")

CONST_RE = r"^(?:[^a-z]*[A-Z][^a-z]+|[^a-z]+[A-Z][^a-z]*)$"
CLASS_RE = r"^[A-Z]"

def all_assign_base(is_ann):
    a = select.ast("ann-assign" if is_ann else "assign")
    v = field("value", ["list", "tuple"])
    e1 = field("elts", "constant")
    e2 = field("elts", "constant", start = gt(e1.start))
    tgt = field("target", "name", static_name = "__all__") if is_ann else field("targets", "name", static_name = "__all__")
    base = a.has(
        tgt,
        v.has(e1.has(child("string-part")), e2.has(child("string-part")).first()).no(
            field("elts", not_("constant")),
            field("elts", "constant").has(child("bytes-part")),
        ),
    ).has(a.scope_id.is_(0), e2.field_index.is_(e1.field_index + 1))
    if not is_ann:
        base = base.count(field("targets"), 1)
    return base, v, e1, e2

def arm_const_before_nonconst(is_ann):
    base, v, e1, e2 = all_assign_base(is_ann)
    return base.has(e1.string_decoded.matches(not_(CONST_RE)), e2.string_decoded.matches(CONST_RE)).emit(v)

def arm_lower_before_upper(is_ann):
    base, v, e1, e2 = all_assign_base(is_ann)
    return base.has(e1.string_decoded.matches(not_(CLASS_RE)), e1.string_decoded.matches(not_(CONST_RE)), e2.string_decoded.matches(CLASS_RE)).emit(v)

def arm_same_bucket(is_ann, branch):
    base, v, e1, e2 = all_assign_base(is_ann)
    if branch == 0:
        return base.has(e1.string_decoded.matches(CONST_RE), e2.string_decoded.matches(CONST_RE), natural_key(e1.string_decoded).is_(gt(natural_key(e2.string_decoded)))).emit(v)
    elif branch == 1:
        return base.has(e1.string_decoded.matches(CONST_RE), e2.string_decoded.matches(CONST_RE), natural_key(e1.string_decoded).is_(natural_key(e2.string_decoded)), e1.string_decoded.is_(gt(e2.string_decoded))).emit(v)
    elif branch == 2:
        return base.has(e1.string_decoded.matches(CLASS_RE), e1.string_decoded.matches(not_(CONST_RE)), e2.string_decoded.matches(CLASS_RE), e2.string_decoded.matches(not_(CONST_RE)), natural_key(e1.string_decoded).is_(gt(natural_key(e2.string_decoded)))).emit(v)
    elif branch == 3:
        return base.has(e1.string_decoded.matches(CLASS_RE), e1.string_decoded.matches(not_(CONST_RE)), e2.string_decoded.matches(CLASS_RE), e2.string_decoded.matches(not_(CONST_RE)), natural_key(e1.string_decoded).is_(natural_key(e2.string_decoded)), e1.string_decoded.is_(gt(e2.string_decoded))).emit(v)
    elif branch == 4:
        return base.has(e1.string_decoded.matches(not_(CLASS_RE)), e1.string_decoded.matches(not_(CONST_RE)), e2.string_decoded.matches(not_(CLASS_RE)), e2.string_decoded.matches(not_(CONST_RE)), natural_key(e1.string_decoded).is_(gt(natural_key(e2.string_decoded)))).emit(v)
    else:
        return base.has(e1.string_decoded.matches(not_(CLASS_RE)), e1.string_decoded.matches(not_(CONST_RE)), e2.string_decoded.matches(not_(CLASS_RE)), e2.string_decoded.matches(not_(CONST_RE)), natural_key(e1.string_decoded).is_(natural_key(e2.string_decoded)), e1.string_decoded.is_(gt(e2.string_decoded))).emit(v)

def arm6(branch):
    a = select.ast("aug-assign", tag = "plusequal")
    v = field("value", ["list", "tuple"])
    e1 = field("elts", "constant")
    e2 = field("elts", "constant", start = gt(e1.start))
    base = a.has(
        field("target", "name", static_name = "__all__"),
        v.has(e1.has(child("string-part")), e2.has(child("string-part")).first()).no(
            field("elts", not_("constant")),
            field("elts", "constant").has(child("bytes-part")),
        ),
    ).has(a.scope_id.is_(0), e2.field_index.is_(e1.field_index + 1))
    if branch == 0:
        return base.has(natural_key(e1.string_decoded).is_(gt(natural_key(e2.string_decoded)))).emit(v)
    else:
        return base.has(natural_key(e1.string_decoded).is_(natural_key(e2.string_decoded)), e1.string_decoded.is_(gt(e2.string_decoded))).emit(v)

def arm7(branch):
    c = select.ast("call")
    v = child(["list", "tuple"])
    e1 = field("elts", "constant")
    e2 = field("elts", "constant", start = gt(e1.start))
    base = c.has(
        field("func", "attribute").has(field("value", "name", static_name = "__all__"), field("attr", "identifier", text = "extend")),
        child("call-arguments").has(
            v.has(e1.has(child("string-part")), e2.has(child("string-part")).first()).no(field("elts", not_("constant"))).first(),
        ).first(),
    ).has(c.scope_id.is_(0), v.field_index.is_(0), e2.field_index.is_(e1.field_index + 1))
    if branch == 0:
        return base.has(natural_key(e1.string_decoded).is_(gt(natural_key(e2.string_decoded)))).emit(v)
    else:
        return base.has(natural_key(e1.string_decoded).is_(natural_key(e2.string_decoded)), e1.string_decoded.is_(gt(e2.string_decoded))).emit(v)

QUERY = query(
    [arm_const_before_nonconst(False), arm_const_before_nonconst(True), arm_lower_before_upper(False), arm_lower_before_upper(True)]
    + [arm_same_bucket(False, b) for b in range(6)]
    + [arm_same_bucket(True, b) for b in range(6)]
    + [arm6(b) for b in range(2)]
    + [arm7(b) for b in range(2)],
    suppress = suppress(["RUF022"]),
)
