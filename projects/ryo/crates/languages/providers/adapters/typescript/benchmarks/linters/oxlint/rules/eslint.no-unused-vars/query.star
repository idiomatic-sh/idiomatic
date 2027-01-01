load("typescript/oxlint/eslint-directives.star", "suppress")

NOT_DTS = not_(r"\.d\..*ts$")
FN_KINDS = ["function-declaration", "function-expression", "arrow-function-expression"]
SCOPE_ROOT = FN_KINDS + ["program"]
DECL_KINDS = ["function-declaration", "class-declaration", "ts-type-alias-declaration", "ts-interface-declaration", "ts-enum-declaration", "ts-module-declaration"]
LOOP_KINDS = ["for-statement", "for-in-statement", "for-of-statement", "while-statement", "do-while-statement"]
DESTRUCT_OUTSIDE = ["ts-function-type", "ts-type-annotation", "arrow-function-expression", "function-expression"]

def arm0():
    x = field("id", "identifier", starts_with = not_("_"), binding_reads = 0)
    n = child("identifier-token")
    return select.glob("**", path_matches = NOT_DTS).ast("variable-declarator").has(
        x.has(n.first()),
        parent("variable-declaration").no(parent("export-named-declaration")),
    ).no(
        ancestor("ts-module-declaration").has(field("id", "identifier", text = "global")),
    ).has(x.binding_id.is_(n.start)).emit(n)

def unless_for_in_of_return():
    n = child("identifier-token")
    return select.glob("**", path_matches = NOT_DTS).ast(["for-in-statement", "for-of-statement"]).has(
        field("body", "return-statement"),
        field("left", "variable-declaration").has(field("declarations", "variable-declarator").has(field("id", "identifier").has(n.first()))),
    ).emit(n)

def arm1():
    x = field("id", "identifier", starts_with = not_("_"), binding_reads = 0, binding_state = "unique-declaration")
    n = child("identifier-token")
    return select.glob("**", path_matches = NOT_DTS).ast(DECL_KINDS).has(x.has(n.first())).no(
        parent(["export-named-declaration", "export-default-declaration", "ts-module-declaration"]),
        child(["keyword", "identifier-token"], text = "declare"),
        ancestor("ts-module-declaration").has(field("id", "identifier", text = "global")),
        field("body", "ts-module-declaration"),
        child("punctuator", text = "."),
    ).emit(n)

def unless_unexported_module_block():
    x = field("id", "identifier", starts_with = not_("_"), binding_reads = 0, binding_state = "unique-declaration")
    n = child("identifier-token")
    return select.glob("**", path_matches = NOT_DTS).ast("ts-module-block").no(field("body", "export-named-declaration")).has(contains(DECL_KINDS).has(x.has(n.first()))).emit(n)

def arm2():
    n = field("local", "identifier", starts_with = not_("_"), binding_reads = 0)
    return select.glob("**", path_matches = [r"\.[cm]?ts$", NOT_DTS]).ast(["import-specifier", "import-default-specifier", "import-namespace-specifier"]).has(n).emit(n)

def arm3():
    n = field("local", "identifier", starts_with = not_("_"), text = not_(["React", "h"]), binding_reads = 0)
    return select.glob("**", path_matches = not_(r"\.[cm]?ts$")).ast(["import-specifier", "import-default-specifier", "import-namespace-specifier"]).has(n).emit(n)

def arm4():
    n = field("param", "identifier", binding_reads = 0)
    return select.glob("**", path_matches = NOT_DTS).ast("catch-clause").has(n).emit(n)

def arm5():
    x = field("params", "identifier", starts_with = not_("_"), binding_reads = 0)
    n = child("identifier-token")
    body = field("body")
    return select.glob("**", path_matches = NOT_DTS).ast(FN_KINDS).has(
        x.has(n.first()),
        body.first(),
    ).no(
        field("params", "rest-element"),
        field("params", "identifier", binding_access = "declaration", binding_reads = gt(0), start = gt(x.start)),
        field("params", "ts-parameter-property", start = gt(x.start)).has(child(["keyword", "identifier-token"], text = ["public", "private", "protected", "readonly"])),
    ).has(n.end.is_(le(body.start))).emit(n)

def arm6():
    x = field("params", "identifier", starts_with = not_("_"), binding_reads = 0)
    n = child("identifier-token")
    return select.glob("**", path_matches = NOT_DTS).ast(FN_KINDS).has(
        x.has(n.first()),
        field("params", "rest-element"),
    ).no(
        field("params", "identifier", binding_access = "declaration", binding_reads = gt(0), start = gt(x.start)),
        field("params", "ts-parameter-property", start = gt(x.start)).has(child(["keyword", "identifier-token"], text = ["public", "private", "protected", "readonly"])),
    ).emit(n)

def arm7():
    x = field("argument", "identifier", starts_with = not_("_"), binding_reads = 0)
    n = child("identifier-token")
    return select.glob("**", path_matches = NOT_DTS).ast("rest-element").has(
        x.has(n.first()),
        parent(FN_KINDS),
    ).emit(n)

def arm8():
    x = field("left", "identifier", starts_with = not_("_"), binding_reads = 0)
    n = child("identifier-token")
    return select.glob("**", path_matches = NOT_DTS).ast("assignment-pattern").has(
        x.has(n.first()),
        parent(FN_KINDS),
    ).emit(n)

def arm9():
    x = contains("identifier", outside = DESTRUCT_OUTSIDE, starts_with = not_("_"), binding_access = "declaration", binding_reads = 0)
    n = child("identifier-token")
    return select.glob("**", path_matches = NOT_DTS).ast(["object-pattern", "array-pattern", "assignment-pattern"]).has(
        parent(FN_KINDS),
        x.has(n.first()),
    ).emit(n)

def arm10():
    x = contains("identifier", outside = DESTRUCT_OUTSIDE, starts_with = not_("_"), binding_access = "declaration", binding_reads = 0)
    n = child("identifier-token")
    return select.glob("**", path_matches = NOT_DTS).ast("variable-declarator").has(
        field("id", ["object-pattern", "array-pattern"]).has(x.has(n.first())),
        parent("variable-declaration").no(parent("export-named-declaration")),
    ).emit(n)

def arm11():
    x = field("name", "identifier", starts_with = not_("_"), binding_reads = 0)
    n = child("identifier-token")
    return select.glob("**", path_matches = NOT_DTS).ast("ts-type-parameter").has(x.has(n.first())).emit(n)

def arm12():
    r = select.glob("**", path_matches = NOT_DTS).ast("identifier", starts_with = not_("_"), binding_reads = 1)
    decl = declaration(["function-declaration", "ts-type-alias-declaration", "ts-interface-declaration"], start = le(r.start), end = ge(r.end))
    x = field("id", "identifier", starts_with = not_("_"), binding_reads = 1)
    n = child("identifier-token")
    return r.has(
        decl.has(x.has(n.first())).no(parent(["export-named-declaration", "export-default-declaration"])),
    ).has(
        r.start.is_(not_(x.start)),
        x.binding_id.is_(r.binding_id),
    ).emit(n)

def arm13():
    r = select.glob("**", path_matches = NOT_DTS).ast("identifier", starts_with = not_("_"), binding_reads = 1, binding_access = ["read", "read-write"])
    vd = declaration("variable-declarator", start = le(r.start), end = ge(r.end))
    x = field("id", "identifier", starts_with = not_("_"), binding_reads = 1)
    n = child("identifier-token")
    fn = field("init", ["function-expression", "arrow-function-expression"], start = le(r.start), end = ge(r.end))
    return r.has(
        vd.has(x.has(n.first()), fn, parent("variable-declaration").no(parent("export-named-declaration"))),
    ).has(
        x.binding_id.is_(r.binding_id),
    ).emit(n)

def arm14():
    r = select.glob("**", path_matches = NOT_DTS).ast("identifier", starts_with = not_("_"), binding_value_reads = 1)
    cls = declaration("class-declaration", start = le(r.start), end = ge(r.end))
    x = field("id", "identifier", starts_with = not_("_"), binding_value_reads = 1)
    n = child("identifier-token")
    body = field("body", "class-body", start = le(r.start), end = ge(r.end))
    return r.has(
        parent("new-expression").has(field("callee", "identifier", start = r.start)),
        cls.has(x.has(n.first()), body).no(parent(["export-named-declaration", "export-default-declaration"])),
    ).has(
        x.binding_id.is_(r.binding_id),
    ).emit(n)

def arm15():
    x = field("id", "identifier", starts_with = not_("_"), binding_reads = 0)
    n = child("identifier-token")
    return select.glob("**", path_matches = NOT_DTS).ast("ts-declare-function").has(x.has(n.first())).no(
        ancestor("ts-module-block"),
        parent("export-named-declaration"),
        child(["keyword", "identifier-token"], text = "declare"),
    ).has(n.start.is_(x.binding_id)).emit(n)

def arm16(branch):
    expr = select.glob("**", path_matches = NOT_DTS).ast(["update-expression", "assignment-expression"])
    target = child("identifier", starts_with = not_("_"), binding_kind = ["var", "let", "const"], binding_reads = gt(0), binding_access = not_("read"))
    x = field("id", "identifier", starts_with = not_("_"))
    n = child("identifier-token")
    declFn = nearest(SCOPE_ROOT)
    r = contains("identifier", outside = ["call-expression", "new-expression", "function-expression", "arrow-function-expression"], binding_access = not_("write"))
    useFn = nearest(SCOPE_ROOT)
    base = expr.has(
        parent("expression-statement"),
        target.has(declaration("variable-declarator").has(x.has(n.first()), parent("variable-declaration").no(parent("export-named-declaration")), declFn)).first(),
        r,
        useFn,
    ).no(
        field("left", not_("identifier")),
        ancestor(LOOP_KINDS, outside = FN_KINDS),
    ).has(
        target.text.is_(r.text),
        x.binding_id.is_(target.binding_id),
        target.binding_id.is_(r.binding_id),
        distinct_count(series_start(r)).is_(x.binding_reads),
    )
    if branch == 0:
        return base.has(expr.op.is_(["++", "--"])).emit(n)
    return base.has(useFn.start.is_(declFn.start)).emit(n)

def arm17(branch):
    expr = select.glob("**", path_matches = NOT_DTS).ast(["update-expression", "assignment-expression"])
    target = child("identifier", starts_with = not_("_"), binding_kind = "parameter", binding_reads = gt(0), binding_access = not_("read"))
    x = declaration("identifier", starts_with = not_("_"))
    n = child("identifier-token")
    declFn = parent(FN_KINDS)
    r = contains("identifier", outside = ["call-expression", "new-expression", "function-expression", "arrow-function-expression"], binding_access = not_("write"))
    useFn = nearest(SCOPE_ROOT)
    base = expr.has(
        parent("expression-statement"),
        target.has(x.has(n.first(), declFn)).first(),
        r,
        useFn,
    ).no(
        field("left", not_("identifier")),
        ancestor(LOOP_KINDS, outside = FN_KINDS),
    ).has(
        target.text.is_(r.text),
        x.binding_id.is_(target.binding_id),
        target.binding_id.is_(r.binding_id),
        distinct_count(series_start(r)).is_(x.binding_reads),
    )
    if branch == 0:
        return base.has(expr.op.is_(["++", "--"])).emit(n)
    return base.has(useFn.start.is_(declFn.start)).emit(n)

def unless_set_override_param():
    n = child("identifier-token")
    return select.glob("**", path_matches = NOT_DTS).ast(["method-definition", "property"]).has(
        child(["keyword", "identifier-token"], text = ["set", "override"]),
        field("value", FN_KINDS).has(field("params", "identifier").has(n.first())),
    ).emit(n)

def unless_set_override_rest():
    n = child("identifier-token")
    return select.glob("**", path_matches = NOT_DTS).ast(["method-definition", "property"]).has(
        child(["keyword", "identifier-token"], text = "set"),
        field("value", FN_KINDS).has(field("params", "rest-element").has(field("argument", "identifier").has(n.first()))),
    ).emit(n)

def unless_set_override_assign():
    n = child("identifier-token")
    return select.glob("**", path_matches = NOT_DTS).ast(["method-definition", "property"]).has(
        child(["keyword", "identifier-token"], text = ["set", "override"]),
        field("value", FN_KINDS).has(field("params", "assignment-pattern").has(field("left", "identifier").has(n.first()))),
    ).emit(n)

def unless_set_override_destruct():
    x = contains("identifier", outside = DESTRUCT_OUTSIDE, starts_with = not_("_"))
    n = child("identifier-token")
    return select.glob("**", path_matches = NOT_DTS).ast(["method-definition", "property"]).has(
        child(["keyword", "identifier-token"], text = ["set", "override"]),
        field("value", FN_KINDS).has(field("params", ["object-pattern", "array-pattern", "assignment-pattern"]).has(x.has(n.first()))),
    ).emit(n)

def arm18(branch):
    v_next = field("params", "identifier")
    x = field("params", "identifier", starts_with = not_("_"))
    n = child("identifier-token")
    base = select.ast(FN_KINDS).has(
        v_next.has(v_next.binding_access.is_("declaration"), v_next.binding_reads.is_(gt(0))).last(),
        x.has(n.first()),
    ).has(x.start.is_(lt(v_next.start)), x.binding_kind.is_("parameter"))
    if branch == 0:
        return base.has(x.binding_reads.is_(0)).emit(n)
    return base.has(x.binding_writes.is_(gt(0))).emit(n)

def arm19(branch):
    p = field("params", ["object-pattern", "array-pattern", "assignment-pattern"])
    x = field("params", "identifier", starts_with = not_("_"))
    n = child("identifier-token")
    base = select.ast(FN_KINDS).has(
        p.has(contains("identifier", binding_access = "declaration", binding_reads = gt(0)).first()).last(),
        x.has(n.first()),
    ).has(x.end.is_(le(p.start)))
    if branch == 0:
        return base.has(x.binding_reads.is_(0)).emit(n)
    return base.has(x.binding_writes.is_(gt(0))).emit(n)

def arm20(branch):
    later = field("params", "ts-parameter-property")
    x = field("params", "identifier", starts_with = not_("_"))
    n = child("identifier-token")
    base = select.ast(FN_KINDS).has(
        later.has(child(["keyword", "identifier-token"], text = ["public", "private", "protected", "readonly"]).first()).last(),
        x.has(n.first()),
    ).has(x.end.is_(le(later.start)))
    if branch == 0:
        return base.has(x.binding_reads.is_(0)).emit(n)
    return base.has(x.binding_writes.is_(gt(0))).emit(n)

def arm21(branch):
    x = field("left", "identifier", starts_with = not_("_"))
    n = child("identifier-token")
    v_next = field("left", "identifier")
    ap_next = field("params", "assignment-pattern").has(v_next.has(v_next.binding_reads.is_(gt(0)))).last()
    base = select.ast(FN_KINDS).has(
        ap_next,
        field("params", "assignment-pattern").has(x.has(n.first())),
    ).has(x.end.is_(le(v_next.start)))
    if branch == 0:
        return base.has(x.binding_reads.is_(0)).emit(n)
    return base.has(x.binding_writes.is_(gt(0))).emit(n)

def arm22(branch):
    x = field("left", "identifier", starts_with = not_("_"))
    n = child("identifier-token")
    v_next = field("params", "identifier")
    base = select.ast(FN_KINDS).has(
        v_next.has(v_next.binding_reads.is_(gt(0))).last(),
        field("params", "assignment-pattern").has(x.has(n.first())),
    ).has(x.end.is_(le(v_next.start)))
    if branch == 0:
        return base.has(x.binding_reads.is_(0)).emit(n)
    return base.has(x.binding_writes.is_(gt(0))).emit(n)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3(), arm4(), arm5(), arm6(), arm7(), arm8(), arm9(), arm10(), arm11(), arm12(), arm13(), arm14(), arm15()] + [arm16(branch) for branch in range(2)] + [arm17(branch) for branch in range(2)],
    unless = [
        unless_for_in_of_return(),
        unless_unexported_module_block(),
        unless_set_override_param(),
        unless_set_override_rest(),
        unless_set_override_assign(),
        unless_set_override_destruct(),
    ] + [arm18(branch) for branch in range(2)] + [arm19(branch) for branch in range(2)] + [arm20(branch) for branch in range(2)] + [arm21(branch) for branch in range(2)] + [arm22(branch) for branch in range(2)],
    suppress = suppress(["no-unused-vars"]),
)
