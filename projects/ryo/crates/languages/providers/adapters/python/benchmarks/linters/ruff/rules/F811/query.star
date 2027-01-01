load("python/ruff/noqa-directives.star", "suppress")

OVERLOAD_DECS = ["typing.overload", "typing_extensions.overload"]
DEF_KINDS = ["function-def", "async-function-def", "class-def"]
FN_KINDS = ["function-def", "async-function-def"]
READ_OUT = ["function-def", "async-function-def", "lambda"]
BODY_OWNERS = [
    "function-def", "async-function-def", "class-def", "module", "if", "for",
    "async-for", "while", "with", "async-with", "try", "except-handler",
    "match-case", "elif-else-clause",
]
IGNORED_RE = r"^(?:_+|_+[a-zA-Z0-9_]*[a-zA-Z0-9]+)$"

def no_prior_read(target):
    return contains("name", outside = READ_OUT, binding_id = target.binding_id, binding_access = ["read", "read-write"], start = lt(target.start))

def prior_def(target):
    return field("body", DEF_KINDS, binding_state = "alternative-declarations", binding_reads = 0, binding_id = target.binding_id, start = lt(target.start)).no(
        field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = OVERLOAD_DECS)),
    ).first()

def prior_def_plain(target):
    return field("body", DEF_KINDS, binding_state = "alternative-declarations", binding_reads = 0, binding_id = target.binding_id, start = lt(target.start)).first()

def prior_alias(target):
    return field("body", ["import", "import-from"]).no(field("module", "identifier", text = "__future__")).has(
        field("names", "alias", binding_state = "alternative-declarations", binding_reads = 0, binding_id = target.binding_id, start = lt(target.start)),
    ).first()

def prior_assign(target):
    return field("body", "assign").has(
        field("targets", "name", binding_state = "alternative-declarations", binding_reads = 0, binding_id = target.binding_id, start = lt(target.start)),
    ).first()

def has_alt_def():
    return field("body", DEF_KINDS, binding_state = "alternative-declarations", binding_reads = 0).first()

def has_alt_alias():
    return field("body", ["import", "import-from"]).has(
        field("names", "alias", binding_state = "alternative-declarations", binding_reads = 0),
    ).first()

def arm_def_def():
    d2 = field("body", DEF_KINDS, binding_state = "alternative-declarations")
    n2 = field("name", "identifier")
    return select.ast(BODY_OWNERS).has(has_alt_def(), d2.has(n2), prior_def(d2)).no(no_prior_read(d2)).has(d2.static_name.matches(not_(IGNORED_RE))).emit(n2)

def arm_alias_alias_bare():
    a2 = field("names", "alias", binding_state = "alternative-declarations")
    return select.ast(BODY_OWNERS).has(
        has_alt_alias(),
        field("body", ["import", "import-from"]).has(a2.no(field("asname", "identifier"))),
        prior_alias(a2),
    ).no(no_prior_read(a2)).emit(a2)

def arm_alias_alias_as():
    a2 = field("names", "alias", binding_state = "alternative-declarations")
    an2 = field("asname", "identifier")
    return select.ast(BODY_OWNERS).has(
        has_alt_alias(),
        field("body", ["import", "import-from"]).has(a2.has(an2)),
        prior_alias(a2),
    ).no(no_prior_read(a2)).emit(an2)

def arm_alias_def():
    d2 = field("body", DEF_KINDS, binding_state = "alternative-declarations")
    n2 = field("name", "identifier")
    return select.ast(BODY_OWNERS).has(has_alt_alias(), d2.has(n2), prior_alias(d2)).no(no_prior_read(d2)).has(d2.static_name.matches(not_(IGNORED_RE))).emit(n2)

def arm_def_alias_bare():
    a2 = field("names", "alias", binding_state = "alternative-declarations")
    return select.ast(BODY_OWNERS).has(
        has_alt_def(),
        field("body", ["import", "import-from"]).has(a2.no(field("asname", "identifier"))),
        prior_def_plain(a2),
    ).no(no_prior_read(a2)).emit(a2)

def arm_def_alias_as():
    a2 = field("names", "alias", binding_state = "alternative-declarations")
    an2 = field("asname", "identifier")
    return select.ast(BODY_OWNERS).has(
        has_alt_def(),
        field("body", ["import", "import-from"]).has(a2.has(an2)),
        prior_def_plain(a2),
    ).no(no_prior_read(a2)).emit(an2)

def arm_alias_assign():
    t2 = field("targets", "name", binding_state = "alternative-declarations", static_name = not_("_"))
    return select.ast(BODY_OWNERS).has(
        has_alt_alias(),
        field("body", "assign").has(t2),
        prior_alias(t2),
    ).no(no_prior_read(t2)).emit(t2)

def arm_def_assign():
    t2 = field("targets", "name", binding_state = "alternative-declarations", static_name = not_("_"))
    return select.ast(BODY_OWNERS).has(
        has_alt_def(),
        field("body", "assign").has(t2),
        prior_def_plain(t2),
    ).no(no_prior_read(t2)).emit(t2)

def arm_def_walrus():
    t2 = field("target", "name", binding_state = "alternative-declarations", static_name = not_("_"))
    fn = field("body", FN_KINDS).has(field("args", "arguments").has(contains("named-expr").has(t2).no(ancestor("arg"))))
    d1 = field("body", DEF_KINDS, binding_state = "alternative-declarations", binding_reads = 0, binding_id = t2.binding_id, start = lt(fn.start)).first()
    return select.ast(BODY_OWNERS).has(
        has_alt_def(),
        fn,
        d1,
    ).no(no_prior_read(t2)).emit(t2)

def arm_alias_with():
    t2 = field("optional-vars", "name", binding_state = "alternative-declarations", static_name = not_("_"))
    return select.ast(BODY_OWNERS).has(
        has_alt_alias(),
        field("body", ["with", "async-with"]).has(field("items", "withitem").has(t2)),
        prior_alias(t2),
    ).no(no_prior_read(t2)).emit(t2)

def arm_assign_with():
    t2 = field("optional-vars", "name", binding_state = "alternative-declarations", static_name = not_("_"))
    return select.ast(BODY_OWNERS).has(
        field("body", ["with", "async-with"]).has(field("items", "withitem").has(t2)),
        prior_assign(t2),
    ).no(no_prior_read(t2)).emit(t2)

def arm_assign_except():
    n2 = field("name", "identifier", text = not_("_"), binding_state = "alternative-declarations")
    return select.ast(BODY_OWNERS).has(
        field("body", "try").has(field("handlers", "except-handler").has(n2)),
        prior_assign(n2),
    ).no(no_prior_read(n2)).emit(n2)

def arm_alias_except():
    n2 = field("name", "identifier", text = not_("_"), binding_state = "alternative-declarations")
    return select.ast(BODY_OWNERS).has(
        has_alt_alias(),
        field("body", "try").has(field("handlers", "except-handler").has(n2)),
        prior_alias(n2),
    ).no(no_prior_read(n2)).emit(n2)

def arm26():
    t2 = select.ast("name", binding_access = "declaration", static_name = not_("_"))
    a1 = shadowed("alias", binding_reads = 0)
    imp = parent(["import", "import-from"])
    return t2.has(parent(["assign", "withitem"]), a1.has(imp.has(parent("module"))), ancestor(FN_KINDS, outside = "class-def")).has(a1.start.is_(lt(t2.start)), imp.text.starts_with(not_("from __future__")))

def unless_arm26_reexport():
    t2 = select.ast("name", binding_access = "declaration", static_name = not_("_"))
    a1 = shadowed("alias", binding_reads = 0)
    orig1 = field("name", "identifier")
    an1 = field("asname", "identifier")
    imp = parent(["import", "import-from"])
    return t2.has(parent(["assign", "withitem"]), a1.has(orig1, an1, imp.has(parent("module"))), ancestor(FN_KINDS, outside = "class-def")).has(a1.start.is_(lt(t2.start)), orig1.text.is_(an1.text))

def arm28():
    a2 = select.ast("alias", static_name = not_("_"))
    a1 = shadowed("alias", binding_reads = 0)
    imp = parent(["import", "import-from"])
    return a2.has(a1.has(imp.has(parent("module"))), ancestor(FN_KINDS, outside = "class-def")).no(field("asname", "identifier")).has(a1.start.is_(lt(a2.start)), imp.text.starts_with(not_("from __future__")))

def arm29():
    a2 = select.ast("alias")
    an2 = field("asname", "identifier", text = not_("_"))
    a1 = shadowed("alias", binding_reads = 0)
    imp = parent(["import", "import-from"])
    return a2.has(a1.has(imp.has(parent("module"))), an2, ancestor(FN_KINDS, outside = "class-def")).has(a1.start.is_(lt(a2.start)), imp.text.starts_with(not_("from __future__"))).emit(an2)

def unless_if_orelse_use_bare():
    a2 = field("names", "alias").no(field("asname", "identifier"))
    return select.ast("if").has(
        ancestor(FN_KINDS, outside = "class-def"),
        field("body", ["import", "import-from"]).has(a2),
        field("orelse").has(contains("name", static_name = a2.static_name, binding_access = ["read", "read-write"])).first(),
    ).no(
        field("body", ["import", "import-from"]).has(field("names", "alias", static_name = a2.static_name, start = lt(a2.start))),
        field("body", DEF_KINDS, static_name = a2.static_name, start = lt(a2.start)),
    ).emit(a2)

def unless_if_orelse_use_as():
    an2 = field("asname", "identifier")
    a2 = field("names", "alias").has(an2)
    return select.ast("if").has(
        ancestor(FN_KINDS, outside = "class-def"),
        field("body", ["import", "import-from"]).has(a2),
        field("orelse").has(contains("name", static_name = a2.static_name, binding_access = ["read", "read-write"])).first(),
    ).no(
        field("body", ["import", "import-from"]).has(field("names", "alias", static_name = a2.static_name, start = lt(a2.start))),
        field("body", DEF_KINDS, static_name = a2.static_name, start = lt(a2.start)),
    ).emit(an2)

def arm30():
    dn = field("targets", "name")
    del_stmt = field("body", "delete").has(dn)
    d1 = field("body", DEF_KINDS, static_name = dn.static_name, start = gt(del_stmt.start))
    d2 = field("body", DEF_KINDS, static_name = dn.static_name, start = gt(d1.start))
    n2 = field("name", "identifier")
    return select.ast(BODY_OWNERS).has(
        del_stmt,
        d1.no(field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = OVERLOAD_DECS))),
        d2.has(n2),
    ).no(
        contains("name", outside = READ_OUT, static_name = dn.static_name, binding_access = ["read", "read-write"], start = gt(d1.start), end = lt(d2.start)),
    ).has(d2.static_name.matches(not_(IGNORED_RE))).emit(n2)

def arm32():
    p = select.ast("arg", static_name = not_("_"))
    a1 = shadowed("alias", binding_reads = 0)
    imp = parent(["import", "import-from"])
    return p.has(a1.has(imp.has(parent("module")))).has(a1.start.is_(lt(p.start)), imp.text.starts_with(not_("from __future__")))

def arm33():
    g = field("body", "global")
    gn = field("names", "identifier")
    return select.ast(FN_KINDS).has(
        g.has(gn),
        field("body", "assign", start = lt(g.start)).has(field("targets", "name", static_name = gn.text, binding_reads = 0)).first(),
    ).emit(gn)

def arm34():
    a2 = field("names", "alias", binding_state = "alternative-declarations")
    return select.ast(BODY_OWNERS).has(
        field("body", "import").has(a2.no(field("asname", "identifier"))),
        field("body", "import").has(field("names", "alias", binding_id = a2.binding_id, start = lt(a2.start), text = not_(a2.text)).no(field("asname", "identifier"))).first(),
    ).emit(a2)

QUERY = query(
    [
        arm_def_def(),
        arm_alias_alias_bare(),
        arm_alias_alias_as(),
        arm_alias_def(),
        arm_def_alias_bare(),
        arm_def_alias_as(),
        arm_alias_assign(),
        arm_def_assign(),
        arm_def_walrus(),
        arm_alias_with(),
        arm_assign_with(),
        arm_assign_except(),
        arm_alias_except(),
        arm26(),
        arm28(),
        arm29(),
        arm30(),
        arm32(),
        arm33(),
    ],
    unless = [arm34(), unless_arm26_reexport(), unless_if_orelse_use_bare(), unless_if_orelse_use_as()],
    suppress = suppress(["F811"]),
)
