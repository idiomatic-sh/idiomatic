load("python/ruff/noqa-directives.star", "suppress")

def join_call(col_branch, sep_var = None):
    sep = sep_var if sep_var != None else field("value", "constant")
    return select.ast("call").has(
        field("func", "attribute", static_name = "join").has(sep.has(child("string-part")).first()),
        child("call-arguments").has(col_branch.no(after(), before())),
    )

def arm0():
    return join_call(
        child(["list", "tuple"]).has(field("elts")).no(
            field("elts", not_(["name", "attribute", "constant", "call"])),
            field("elts", "constant", text = ["None", "..."]),
            field("elts", "constant").has(child("bytes-part")),
        ),
    )

def arm1():
    return join_call(child(["list", "tuple"]).has(field("elts", "call").has(field("func", not_(["name", "attribute"])))))

def arm2():
    return join_call(child(["list", "tuple"]).has(field("elts", "call").has(field("func", "attribute").has(contains(not_(["name", "attribute"]))))))

def arm3():
    return join_call(child(["list", "tuple"]).has(field("elts", "call").has(child("call-arguments").has(child()))))

def arm4(non_str_elt):
    e1 = field("elts", "constant")
    e2 = field("elts", "constant")
    return join_call(
        child(["list", "tuple"]).has(
            non_str_elt,
            e1.has(e1.string_decoded.matches(r"'"), child("string-part")).first(),
            e2.has(e2.string_decoded.matches(r"\x22"), child("string-part")).first(),
        ),
    )

def arm5(non_str_elt):
    sep = field("value", "constant")
    return join_call(child(["list", "tuple"]).has(non_str_elt), sep).has(
        sep.string_decoded.matches(r"'"),
        sep.string_decoded.matches(r"\x22"),
    )

def arm6(non_str_elt):
    e = field("elts", "constant")
    return join_call(child(["list", "tuple"]).has(e.has(child("string-part")), non_str_elt)).has(
        e.string_decoded.matches(r"'"),
        e.string_decoded.matches(r"\x22"),
    )

def arm_cross(non_str_elt, q_elt, q_sep):
    e = field("elts", "constant")
    sep = field("value", "constant")
    return join_call(child(["list", "tuple"]).has(e.has(child("string-part")), non_str_elt), sep).has(
        e.string_decoded.matches(q_elt),
        sep.string_decoded.matches(q_sep),
    )

def raw_nl_arms(col_extras, extra_sep_conds = []):
    arms = []
    for nl_on_raw in [True, False]:
        raw_e = field("elts", "constant")
        rt = contains("string", matches = r"^[rR]")
        sep = field("value", "constant")
        col = child(["list", "tuple"]).has(raw_e.has(rt), *col_extras(sep))
        base = join_call(col, sep)
        conds = [raw_e.string_decoded.matches(r"\n") if nl_on_raw else sep.string_decoded.matches(r"\n")]
        for fn in extra_sep_conds:
            conds.append(fn(sep))
        arms.append(base.has(*conds))
    return arms

def raw_nl_count_arms(q3_re, count_elt_fn, extra_sep_conds = []):
    arms = []
    for nl_on_raw in [True, False]:
        raw_e = field("elts", "constant")
        rt = contains("string", matches = r"^[rR]")
        q3 = field("elts", "constant")
        sep = field("value", "constant")
        col = child(["list", "tuple"]).has(
            raw_e.has(rt),
            q3.has(q3.string_decoded.matches(q3_re), child("string-part")).first(),
        ).count(count_elt_fn(), gt(1))
        base = join_call(col, sep)
        conds = [raw_e.string_decoded.matches(r"\n") if nl_on_raw else sep.string_decoded.matches(r"\n")]
        for fn in extra_sep_conds:
            conds.append(fn(sep))
        arms.append(base.has(*conds))
    return arms

def build_unless():
    u = [arm1(), arm2(), arm3()]
    for non_str in [field("elts", not_("constant")), field("elts", "constant").no(child("string-part"))]:
        u.append(arm4(non_str))
        u.append(arm5(non_str))
        u.append(arm6(non_str))
        u.append(arm_cross(non_str, r"'", r"\x22"))
        u.append(arm_cross(non_str, r"\x22", r"'"))

    def dq_sq(_):
        dq = field("elts", "constant")
        sq = field("elts", "constant")
        return [
            dq.has(dq.string_decoded.matches(r"\x22\x22\x22"), child("string-part")).first(),
            sq.has(sq.string_decoded.matches(r"'''"), child("string-part")).first(),
        ]
    u += raw_nl_arms(dq_sq)

    def sq_elt():
        q = field("elts", "constant")
        return q.has(q.string_decoded.matches(r"'"), child("string-part"))
    def dq_elt():
        q = field("elts", "constant")
        return q.has(q.string_decoded.matches(r"\x22"), child("string-part"))
    u += raw_nl_count_arms(r"\x22\x22\x22", sq_elt)
    u += raw_nl_count_arms(r"'''", dq_elt)

    def q3_and_e1(q3_re, e1_re):
        def f(_):
            q3 = field("elts", "constant")
            e1 = field("elts", "constant")
            return [
                q3.has(q3.string_decoded.matches(q3_re), child("string-part")).first(),
                e1.has(e1.string_decoded.matches(e1_re), child("string-part")).first(),
            ]
        return f
    u += raw_nl_arms(q3_and_e1(r"\x22\x22\x22", r"'"), [lambda sep: sep.string_decoded.matches(r"'")])
    u += raw_nl_arms(q3_and_e1(r"'''", r"\x22"), [lambda sep: sep.string_decoded.matches(r"\x22")])

    u += raw_nl_count_arms(r"\x22\x22\x22", lambda: field("elts", "constant", string_decoded = ""), [lambda sep: sep.string_decoded.matches(r"'")])
    u += raw_nl_count_arms(r"'''", lambda: field("elts", "constant", string_decoded = ""), [lambda sep: sep.string_decoded.matches(r"\x22")])

    def q3_and_empty(q3_re):
        def f(_):
            q3 = field("elts", "constant")
            return [
                q3.has(q3.string_decoded.matches(q3_re), child("string-part")).first(),
                field("elts", "constant", string_decoded = "").has(child("string-part")).first(),
            ]
        return f
    u += raw_nl_arms(q3_and_empty(r"\x22\x22\x22"), [lambda sep: sep.string_decoded.starts_with("''"), lambda sep: sep.string_decoded.ends_with("'")])
    u += raw_nl_arms(q3_and_empty(r"\x22\x22\x22"), [lambda sep: sep.string_decoded.starts_with("'"), lambda sep: sep.string_decoded.ends_with("''")])
    u += raw_nl_arms(q3_and_empty(r"'''"), [lambda sep: sep.string_decoded.matches(r"^\x22\x22"), lambda sep: sep.string_decoded.matches(r"\x22$")])
    u += raw_nl_arms(q3_and_empty(r"'''"), [lambda sep: sep.string_decoded.matches(r"^\x22"), lambda sep: sep.string_decoded.matches(r"\x22\x22$")])
    return u

QUERY = query(
    arm0(),
    unless = build_unless(),
    suppress = suppress(["FLY002"]),
)
