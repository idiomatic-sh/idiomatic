load("python/ruff/noqa-directives.star", "suppress")

FN_KINDS = ["function-def", "async-function-def"]
SCOPE_OUT = ["function-def", "async-function-def", "class-def", "lambda"]
CAST_QNS = ["typing.cast", "typing_extensions.cast"]
TYPING_MODS = ["typing", "typing_extensions"]
TC_QNS = ["typing.TYPE_CHECKING", "typing_extensions.TYPE_CHECKING"]

def alias_scope(branch):
    if branch == 0:
        return select.ast("alias", binding_value_reads = 0, binding_depth = gt(0))
    return select.ast("alias", binding_value_reads = 0, scope_id = 0)

def arm0(branch):
    a = alias_scope(branch)
    return a.has(parent("import").no(parent("class-def"))).no(field("asname", "identifier"))

def arm1(branch):
    a = alias_scope(branch)
    n = field("name", "identifier")
    an = field("asname", "identifier")
    return a.has(n, an, parent("import").no(parent("class-def"))).has(n.static_name.is_(not_(an.static_name))).emit(an)

def arm2(branch):
    a = alias_scope(branch)
    return a.has(field("name", "identifier", text = not_("*")), parent("import-from").no(parent("class-def"), field("module", "identifier", static_name = "__future__"))).no(field("asname", "identifier"))

def arm3(branch):
    a = alias_scope(branch)
    n = field("name", "identifier", text = not_("*"))
    an = field("asname", "identifier")
    return a.has(n, an, parent("import-from").no(parent("class-def"), field("module", "identifier", static_name = "__future__"))).has(n.static_name.is_(not_(an.static_name))).emit(an)

def unless_fn_global_bare():
    gn = field("names", "identifier")
    a = field("names", "alias", binding_value_reads = 0, static_name = gn.text)
    return select.ast("global", starts_with = "global").has(
        gn.has(
            parent("global").has(
                nearest(FN_KINDS, outside = "class-def").has(
                    contains(["import", "import-from"], outside = SCOPE_OUT).has(a.no(field("asname", "identifier"))),
                ),
            ),
        ),
    ).emit(a)

def unless_fn_global_as():
    gn = field("names", "identifier")
    an = field("asname", "identifier", text = gn.text)
    return select.ast("global", starts_with = "global").has(
        gn.has(
            parent("global").has(
                nearest(FN_KINDS, outside = "class-def").has(
                    contains(["import", "import-from"], outside = SCOPE_OUT).has(field("names", "alias", binding_value_reads = 0).has(an)),
                ),
            ),
        ),
    ).emit(an)

def arm_cast_only_import(typing_imp, state_val):
    a = declaration("alias", binding_value_reads = gt(0), binding_depth = gt(0), binding_state = state_val)
    mod_has = [
        field("body", ["import", "import-from"]).has(field("names", "alias", static_name = a.static_name)).first(),
    ]
    if typing_imp != None:
        mod_has = [typing_imp] + mod_has
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = CAST_QNS).first(),
        child("call-arguments").has(
            contains("name").has(
                a.no(field("asname", "identifier")).has(
                    parent(["import", "import-from"]).no(parent("module"), parent("class-def")).has(
                        nearest(FN_KINDS, outside = "class-def").no(
                            contains("name", binding_id = a.binding_id).no(
                                parent("delete"),
                                ancestor("call").has(field("func", ["name", "attribute"], qualified_name = CAST_QNS)),
                            ),
                        ).has(
                            ancestor("module").has(*mod_has).no(
                                field("body", "delete").has(field("targets", "name", static_name = a.static_name)),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    ).emit(a)

def arm4():
    return arm_cast_only_import(
        field("body", "import-from").has(
            field("module", "identifier", text = TYPING_MODS),
            field("names", "alias", binding_value_reads = gt(0)).has(field("name", "identifier", text = ["cast", "*"])),
        ).first(),
        "unique-declaration",
    )

def arm5():
    return arm_cast_only_import(
        field("body", "import").has(
            field("names", "alias", binding_value_reads = gt(0)).has(field("name", "identifier", text = TYPING_MODS)),
        ).first(),
        "unique-declaration",
    )

def arm6():
    a = declaration("alias", binding_value_reads = gt(0), binding_depth = gt(0), binding_state = "unique-declaration")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = CAST_QNS).first(),
        child("call-arguments").has(
            contains("name").has(
                a.no(field("asname", "identifier")).has(
                    parent(["import", "import-from"]).has(
                        parent(FN_KINDS).has(
                            field("body", "import-from").has(
                                field("module", "identifier", text = TYPING_MODS),
                                field("names", "alias", binding_value_reads = gt(0)).has(field("name", "identifier", text = ["cast", "*"])),
                            ).first(),
                            parent("module").has(
                                field("body", "import-from").has(field("names", "alias", static_name = a.static_name)).first(),
                            ).no(field("body", "delete").has(field("targets", "name", static_name = a.static_name))),
                        ).no(
                            contains("name", binding_id = a.binding_id).no(
                                parent("delete"),
                                ancestor("call").has(field("func", ["name", "attribute"], qualified_name = CAST_QNS)),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    ).emit(a)

def arm7():
    return arm_cast_only_import(None, "alternative-declarations")

def arm8():
    a = field("names", "alias", binding_value_reads = 0)
    n = field("name", "identifier")
    return select.ast("module").has(
        field("body", "assign").has(field("targets", "name", static_name = "__all__")).first(),
        field("body", ["import", "import-from"]).has(a.has(n).no(field("asname", "identifier"))),
        field("body", "assign").has(field("targets", "name", static_name = "__all__"), field("value", ["list", "tuple"]).has(child("constant", string_decoded = n.text)).first()).first(),
    ).emit(a)

def arm9():
    an = field("asname", "identifier")
    return select.ast("module").has(
        field("body", "assign").has(field("targets", "name", static_name = "__all__")).first(),
        field("body", ["import", "import-from"]).has(field("names", "alias", binding_value_reads = 0).has(an)),
        field("body", "assign").has(field("targets", "name", static_name = "__all__"), field("value", ["list", "tuple"]).has(child("constant", string_decoded = an.text)).first()).first(),
    ).emit(an)

def arm10():
    first_s = field("body").first()
    a = field("names", "alias", binding_value_reads = 0)
    g = field("body", "global", start = gt(a.start))
    return select.ast("module").has(
        field("body", "global").first(),
        first_s,
        field("body", ["import", "import-from"]).has(a.no(field("asname", "identifier"))),
        g.has(field("names", "identifier", text = a.static_name)).first(),
    ).has(g.start.is_(gt(first_s.start))).emit(a)

def arm11():
    first_s = field("body").first()
    an = field("asname", "identifier")
    a = field("names", "alias", binding_value_reads = 0)
    g = field("body", "global", start = gt(a.start))
    return select.ast("module").has(
        field("body", "global").first(),
        first_s,
        field("body", ["import", "import-from"]).has(a.has(an)),
        g.has(field("names", "identifier", text = an.text)).first(),
    ).has(g.start.is_(gt(first_s.start))).emit(an)

def arm12_fn():
    a = select.ast("alias", binding_value_reads = 0, binding_depth = gt(0))
    return a.no(field("asname", "identifier")).has(
        nearest(FN_KINDS, outside = "class-def").has(
            contains("name", outside = SCOPE_OUT, static_name = a.static_name, start = gt(a.start)).has(parent("delete")).first(),
        ),
    )

def arm12_mod():
    a = field("names", "alias", binding_value_reads = 0)
    return select.ast("module").has(
        contains(["import", "import-from"], outside = SCOPE_OUT).has(a.no(field("asname", "identifier"))),
        contains("name", outside = SCOPE_OUT, static_name = a.static_name, start = gt(a.start)).has(parent("delete")).first(),
    ).emit(a)

def arm13_fn():
    a = select.ast("alias", binding_value_reads = 0, binding_depth = gt(0))
    an = field("asname", "identifier")
    return a.has(
        an,
        nearest(FN_KINDS, outside = "class-def").has(
            contains("name", outside = SCOPE_OUT, static_name = an.static_name, start = gt(a.start)).has(parent("delete")).first(),
        ),
    ).emit(an)

def arm13_mod():
    a = field("names", "alias", binding_value_reads = 0)
    an = field("asname", "identifier")
    return select.ast("module").has(
        contains(["import", "import-from"], outside = SCOPE_OUT).has(a.has(an)),
        contains("name", outside = SCOPE_OUT, static_name = an.static_name, start = gt(a.start)).has(parent("delete")).first(),
    ).emit(an)

def arm14():
    a = field("names", "alias", binding_value_reads = 0, binding_depth = gt(0))
    return select.ast(FN_KINDS).has(
        field("body", "nonlocal").first(),
        contains(["import", "import-from"], outside = SCOPE_OUT).has(a.no(field("asname", "identifier"))),
        field("body", "nonlocal").has(field("names", "identifier", text = a.static_name, binding_state = not_("unbound"))).first(),
    ).emit(a)

def arm15():
    an = field("asname", "identifier")
    return select.ast(FN_KINDS).has(
        field("body", "nonlocal").first(),
        contains(["import", "import-from"], outside = SCOPE_OUT).has(field("names", "alias", binding_value_reads = 0, binding_depth = gt(0)).has(an)),
        field("body", "nonlocal").has(field("names", "identifier", text = an.text, binding_state = not_("unbound"))).first(),
    ).emit(an)

def arm16():
    a = field("names", "alias", binding_depth = gt(0))
    return select.ast(FN_KINDS).has(
        field("body", ["import", "import-from"]).has(a.no(field("asname", "identifier"))),
        contains(FN_KINDS, outside = "class-def", start = gt(a.start)).has(field("body", "nonlocal").has(field("names", "identifier", text = a.static_name))),
    ).emit(a)

def arm17():
    a = field("names", "alias", binding_value_reads = 0, binding_state = "alternative-declarations")
    return select.ast(["module"] + FN_KINDS).has(
        field("body", ["import", "import-from"]).has(a.no(field("asname", "identifier"))),
        contains("name", outside = SCOPE_OUT, static_name = a.static_name, start = gt(a.start), binding_access = ["read", "read-write"]).no(
            parent("delete"),
            ancestor("call").has(field("func", ["name", "attribute"], qualified_name = CAST_QNS)),
        ),
    ).emit(a)

def arm18():
    a = field("names", "alias", binding_value_reads = 0)
    return select.ast("module").has(
        contains(["import", "import-from"], outside = SCOPE_OUT).has(a.no(field("asname", "identifier"))),
        contains("name", outside = SCOPE_OUT, static_name = a.static_name, start = lt(a.start), binding_access = ["read", "read-write"]).no(parent("delete")),
    ).emit(a)

def arm19():
    a = select.ast("alias", binding_value_reads = 0, binding_depth = gt(0))
    r = contains("name", outside = SCOPE_OUT, static_name = a.static_name, start = lt(a.start), binding_access = ["read", "read-write"])
    return a.no(field("asname", "identifier")).has(
        nearest(FN_KINDS, outside = "class-def").has(r.no(parent("delete"))),
    ).no(
        ancestor("elif-else-clause", outside = SCOPE_OUT, start = ge(r.end)).has(
            parent("if").has(field("test", end = le(r.start))),
        ),
    )

def arm20():
    a = field("names", "alias", binding_value_reads = 0)
    return select.ast("module").has(
        field("body", ["import", "import-from"]).has(a.no(field("asname", "identifier"))),
        field("body", "class-def").has(
            field("body", "if").has(field("body", "delete").has(field("targets", "name", static_name = a.static_name))),
            contains("name", outside = SCOPE_OUT, static_name = a.static_name).no(parent("delete")).first(),
        ).first(),
    ).emit(a)

def arm21():
    a = field("names", "alias", binding_value_reads = 0)
    return select.ast("module").has(
        field("body", ["import", "import-from"]).has(a.no(field("asname", "identifier"))),
        field("body", FN_KINDS).has(
            field("body", "if").has(
                field("orelse", "elif-else-clause").has(contains(["import", "import-from"]).no(parent(["module", "function-def", "async-function-def", "class-def"])).has(field("names", "alias", binding_depth = gt(0), static_name = a.static_name))),
                field("body").has(contains("name", static_name = a.static_name).no(parent("delete"))).first(),
            ),
        ).first(),
    ).emit(a)

def arm22():
    a2 = field("names", "alias", binding_value_reads = 0)
    return select.ast("module").has(
        field("body", ["import", "import-from"]).has(a2.no(field("asname", "identifier"))),
        field("body", "if").has(
            field("orelse", "elif-else-clause").has(field("body", "delete").has(field("targets", "name", static_name = a2.static_name))),
            field("body", ["import", "import-from"]).has(field("names", "alias", static_name = a2.static_name).no(field("asname", "identifier"))).first(),
        ).first(),
    ).emit(a2)

def arm23():
    a1 = field("names", "alias", binding_value_reads = 0)
    imp1 = field("body", ["import", "import-from"]).has(a1.no(field("asname", "identifier")))
    if_stmt = field("body", "if", start = gt(imp1.start)).has(
        field("body", ["import", "import-from"]).has(field("names", "alias", binding_state = "alternative-declarations", static_name = a1.static_name).no(field("asname", "identifier"))),
    )
    return select.ast("module").has(imp1, if_stmt.first()).emit(a1)

def arm_cast_str(is_attr, in_tc):
    c = child("constant").first()
    a = field("names", "alias", binding_value_reads = 0, static_name = c.string_decoded)
    if is_attr:
        typing_imp = field("body", "import").has(field("names", "alias").has(field("name", "identifier", text = TYPING_MODS))).first()
        cast_func = field("func", "attribute", static_name = "cast", qualified_name = CAST_QNS).first()
    else:
        typing_imp = field("body", "import-from").has(field("module", "identifier", text = TYPING_MODS), field("names", "alias").has(field("name", "identifier", text = ["cast", "*"]))).first()
        cast_func = field("func", "name", qualified_name = CAST_QNS).first()
    if in_tc:
        imp_holder = field("body", "if").has(field("test", ["name", "attribute"], qualified_name = TC_QNS), field("body", ["import", "import-from"]).has(a.no(field("asname", "identifier"))))
    else:
        imp_holder = field("body", ["import", "import-from"]).has(a.no(field("asname", "identifier")))
    return select.ast("call").has(
        cast_func,
        child("call-arguments").has(c).first(),
        ancestor("module").has(typing_imp, imp_holder),
    ).emit(a)

def arm28():
    a = field("names", "alias", binding_value_reads = 0)
    return select.ast("module").has(
        field("body", "import-from").has(field("module", "identifier", text = "__future__"), field("names", "alias").has(field("name", "identifier", text = "annotations"))).first(),
        field("body", ["import", "import-from"]).has(a.no(field("asname", "identifier"))),
        contains("name", static_name = a.static_name).has(ancestor("ann-assign").has(field("annotation"))),
    ).emit(a)

def arm29():
    a2 = field("names", "alias", binding_value_reads = 0, binding_state = "alternative-declarations")
    a0 = field("names", "alias", binding_id = a2.binding_id, start = lt(a2.start))
    r = contains("name", outside = SCOPE_OUT, start = gt(a0.start))
    return select.ast("module").has(
        field("body", ["import", "import-from"]).has(a2.no(field("asname", "identifier"))),
        field("body", "import").has(a0.no(field("asname", "identifier"))).first(),
        r.has(
            declaration("alias", binding_value_reads = gt(0)).has(
                field("name", "identifier", text = not_(a0.text)),
                field("asname", "identifier", text = r.static_name),
                parent("import").has(parent("module")),
            ),
        ).no(parent("delete")).first(),
    ).no(field("body", "delete")).emit(a2)

def arm30():
    a2 = field("names", "alias", binding_value_reads = 0, binding_state = "alternative-declarations")
    a0 = field("names", "alias", binding_id = a2.binding_id, start = lt(a2.start))
    r = contains("name", outside = SCOPE_OUT, start = gt(a0.start))
    n1 = field("name", "identifier", text = not_(a0.text))
    return select.ast("module").has(
        field("body", ["import", "import-from"]).has(a2.no(field("asname", "identifier"))),
        field("body", "import").has(a0.no(field("asname", "identifier"))).first(),
        field("body", "delete").first(),
        r.has(
            declaration("alias", binding_value_reads = gt(0)).has(
                n1,
                field("asname", "identifier", text = r.static_name),
                parent("import").has(
                    parent("module").no(
                        field("body", "delete", start = lt(a2.start)).has(field("targets", "name", static_name = n1.text, start = gt(r.start))),
                    ),
                ),
            ),
        ).no(parent("delete")).first(),
    ).emit(a2)

def arm31():
    a0 = field("names", "alias", binding_value_reads = 0)
    n1 = field("name", "identifier", text = not_(a0.text))
    return select.ast("module").has(
        field("body", "import").has(a0.no(field("asname", "identifier"))),
        field("body", "import", start = gt(a0.start)).has(
            field("names", "alias", binding_value_reads = gt(0), binding_state = "alternative-declarations", binding_id = a0.binding_id).has(
                n1,
                field("asname", "identifier", text = n1.text),
            ),
        ).first(),
        contains("name", outside = SCOPE_OUT, binding_id = a0.binding_id).no(parent("delete")).first(),
    ).emit(a0)

QUERY = query(
    [arm0(b) for b in range(2)] + [arm1(b) for b in range(2)] + [arm2(b) for b in range(2)] + [arm3(b) for b in range(2)] + [arm4(), arm5(), arm6(), arm7()],
    unless = [
        unless_fn_global_bare(), unless_fn_global_as(),
        arm8(), arm9(), arm10(), arm11(), arm12_fn(), arm12_mod(), arm13_fn(), arm13_mod(), arm14(), arm15(),
        arm16(), arm17(), arm18(), arm19(), arm20(), arm21(), arm22(), arm23(),
        arm_cast_str(True, False), arm_cast_str(False, False), arm_cast_str(True, True), arm_cast_str(False, True),
        arm28(), arm29(), arm30(), arm31(),
    ],
    suppress = suppress(["F401"]),
)
