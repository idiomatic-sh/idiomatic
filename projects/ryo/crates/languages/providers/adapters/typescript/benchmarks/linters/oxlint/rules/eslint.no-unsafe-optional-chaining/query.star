load("typescript/oxlint/eslint-directives.star", "suppress")

TS_WRAPPERS = ["ts-as-expression", "ts-type-assertion", "ts-non-null-expression"]

def chain_in_slot(owner_kind, slot_field, extra_no_qdot = False):
    arms = []
    def mk(inner, n):
        s = select.ast(owner_kind).has(field(slot_field, inner))
        if extra_no_qdot:
            s = s.no(child("punctuator", text = "?."))
        return s.emit(n)

    n0 = field(slot_field, "chain-expression")
    s0 = select.ast(owner_kind).has(n0)
    if extra_no_qdot:
        s0 = s0.no(child("punctuator", text = "?."))
    arms.append(s0.emit(n0))

    n1 = field("right", "chain-expression")
    arms.append(mk("logical-expression", n1).has(field(slot_field, "logical-expression").has(n1)) if False else (select.ast(owner_kind).has(field(slot_field, "logical-expression").has(n1)).no(child("punctuator", text = "?.")).emit(n1) if extra_no_qdot else select.ast(owner_kind).has(field(slot_field, "logical-expression").has(n1)).emit(n1)))

    n2 = field("left", "chain-expression")
    s2 = select.ast(owner_kind).has(field(slot_field, "logical-expression").has(n2, field("operator", "punctuator", text = "&&")))
    arms.append((s2.no(child("punctuator", text = "?.")) if extra_no_qdot else s2).emit(n2))

    n3 = field("consequent", "chain-expression")
    s3 = select.ast(owner_kind).has(field(slot_field, "conditional-expression").has(n3))
    arms.append((s3.no(child("punctuator", text = "?.")) if extra_no_qdot else s3).emit(n3))

    n4 = field("alternate", "chain-expression")
    s4 = select.ast(owner_kind).has(field(slot_field, "conditional-expression").has(n4))
    arms.append((s4.no(child("punctuator", text = "?.")) if extra_no_qdot else s4).emit(n4))

    n5 = field("expressions", "chain-expression").no(before())
    s5 = select.ast(owner_kind).has(field(slot_field, "sequence-expression").has(n5))
    arms.append((s5.no(child("punctuator", text = "?.")) if extra_no_qdot else s5).emit(n5))

    n6 = field("expression", "chain-expression")
    s6 = select.ast(owner_kind).has(field(slot_field, TS_WRAPPERS).has(n6))
    arms.append((s6.no(child("punctuator", text = "?.")) if extra_no_qdot else s6).emit(n6))

    n7 = field("argument", "chain-expression")
    s7 = select.ast(owner_kind).has(field(slot_field, "await-expression").has(n7))
    arms.append((s7.no(child("punctuator", text = "?.")) if extra_no_qdot else s7).emit(n7))
    return arms

def extra_arms():
    arms = []
    # arm16: (a || b?.c)! .foo
    n16 = field("right", "chain-expression")
    arms.append(select.ast("member-expression").no(child("punctuator", text = "?.")).has(field("object", TS_WRAPPERS).has(field("expression", "logical-expression").has(n16))).emit(n16))
    # arm17: tagged-template-expression
    n17 = field("tag", "chain-expression")
    arms.append(select.ast("tagged-template-expression").has(n17).emit(n17))
    # arm18: destructuring assignment
    n18 = field("right", "chain-expression")
    arms.append(select.ast("assignment-expression").has(field("left", ["object-pattern", "array-pattern"]), n18).emit(n18))
    # spread in array
    n_sp = field("argument", "chain-expression")
    arms.append(select.ast("array-expression").has(field("elements", "spread-element").has(n_sp)).emit(n_sp))
    # arm19: binary with keyword operator (in / instanceof)
    n19 = field("right", "chain-expression")
    arms.append(select.ast("binary-expression").has(n19, field("operator", "keyword")).emit(n19))
    # arm20: destructuring variable-declarator
    n20 = field("init", "chain-expression")
    arms.append(select.ast("variable-declarator").has(field("id", ["object-pattern", "array-pattern"]), n20).emit(n20))
    # arm21: wrapped destructuring variable-declarator
    n21 = field("expression", "chain-expression")
    arms.append(select.ast("variable-declarator").has(field("id", ["object-pattern", "array-pattern"]), field("init", TS_WRAPPERS).has(n21)).emit(n21))
    # arm22: for-of
    n22 = field("right", "chain-expression")
    arms.append(select.ast("for-of-statement").has(n22).emit(n22))
    # arm23: extends
    n23 = field("super-class", "chain-expression")
    arms.append(select.ast(["class-declaration", "class-expression"]).has(n23).emit(n23))
    # arm24: nested destructuring default
    n24 = field("right", "chain-expression")
    arms.append(select.ast("assignment-pattern").has(field("left", ["object-pattern", "array-pattern"]), n24, ancestor(["object-pattern", "array-pattern"])).emit(n24))
    return arms

QUERY = query(
    chain_in_slot(["call-expression", "new-expression"], "callee", True) +
    chain_in_slot("member-expression", "object", True) +
    extra_arms(),
    suppress = suppress(["no-unsafe-optional-chaining"]),
)
