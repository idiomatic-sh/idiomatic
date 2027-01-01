load("python/ruff/noqa-directives.star", "suppress")

COND_PARENTS = ["if", "while", "if-exp", "assert", "elif-else-clause"]

def apply_falsy(base, v, branch):
    if branch == 0:
        return base.has(v.text.is_(["False", "None"]))
    elif branch == 1:
        return base.has(v.numeric_float.is_(0), v.numeric_value.is_(0))
    elif branch == 2:
        return base.has(v.numeric_float.is_(1), v.numeric_digits.matches(not_(r"[1-9]")))
    elif branch == 3:
        return base.has(v.numeric_digits.matches(not_(r"[1-9]")), v.numeric_digits.matches(r"[jJ]$"))
    else:
        return base.has(v.string_decoded.is_(""))

def apply_truthy(base, v, branch):
    if branch == 0:
        return base.has(v.text.is_("True"))
    elif branch == 1:
        return base.has(v.text.is_("..."))
    elif branch == 2:
        return base.has(v.numeric_value.is_(not_(0)))
    elif branch == 3:
        return base.has(v.numeric_float.is_(1), v.numeric_digits.matches(r"[1-9]"))
    else:
        return base.has(v.string_decoded.is_(not_("")))

def arm0(branch):
    v = field("values", "constant")
    base = select.ast("bool-op").has(child("name-token", text = "and"), v, parent(COND_PARENTS))
    return apply_falsy(base, v, branch)

def arm1(branch):
    v = field("values", "constant")
    last_v = field("values")
    base = select.ast("bool-op").has(
        child("name-token", text = "and"),
        v.no(after()),
        last_v.no(before()).last(),
    ).no(parent(COND_PARENTS)).has(v.start.is_(lt(last_v.start)))
    return apply_falsy(base, v, branch).emit(v).span(v, last_v)

def arm2(branch):
    v_prev = field("values", not_("constant"))
    v = field("values", "constant", start = gt(v_prev.start))
    last_v = field("values")
    base = select.ast("bool-op").has(
        child("name-token", text = "and"),
        v_prev,
        v.first(),
        last_v.no(before()).last(),
    ).no(parent(COND_PARENTS)).has(
        v.field_index.is_(v_prev.field_index + 1),
        v.start.is_(lt(last_v.start)),
        between(v_prev, v).matches(not_(r"\(")),
    )
    return apply_falsy(base, v, branch).emit(v).span(v, last_v)

def arm3(branch):
    v_prev = field("values", not_("constant"))
    v = field("values", "constant", start = gt(v_prev.start))
    lp = child("lpar", end = v.start)
    last_v = field("values")
    base = select.ast("bool-op").has(
        child("name-token", text = "and").first(),
        v_prev,
        v.first(),
        lp.first(),
        last_v.no(before()).last(),
    ).no(parent(COND_PARENTS)).has(v.field_index.is_(v_prev.field_index + 1), v.start.is_(lt(last_v.start)))
    return apply_falsy(base, v, branch).emit(lp).span(lp, last_v)

def arm4(t_branch, f_branch):
    v0 = field("values", "constant")
    v = field("values", "constant", start = gt(v0.start))
    last_v = field("values")
    base = select.ast("bool-op").has(
        child("name-token", text = "and"),
        v0.no(after("constant")),
        v.first(),
        last_v.no(before()).last(),
    ).no(parent(COND_PARENTS)).has(v.field_index.is_(v0.field_index + 1))
    return apply_falsy(apply_truthy(base, v0, t_branch), v, f_branch).emit(v0).span(v0, last_v)

QUERY = query(
    [arm0(b) for b in range(5)]
    + [arm1(b) for b in range(5)]
    + [arm2(b) for b in range(5)]
    + [arm3(b) for b in range(5)]
    + [arm4(tb, fb) for tb in range(5) for fb in range(5)],
    suppress = suppress(["SIM223"]),
)
