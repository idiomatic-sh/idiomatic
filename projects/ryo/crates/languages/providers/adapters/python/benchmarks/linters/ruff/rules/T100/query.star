load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(f).has(f.qualified_name.is_(["pdb.set_trace", "pudb.set_trace", "ipdb.set_trace", "ipdb.sset_trace", "IPython.terminal.embed.InteractiveShellEmbed", "IPython.frontend.terminal.embed.InteractiveShellEmbed", "celery.contrib.rdb.set_trace", "builtins.breakpoint", "debugpy.breakpoint", "debugpy.listen", "debugpy.wait_for_client", "ptvsd.break_into_debugger", "ptvsd.wait_for_attach", "sys.breakpointhook", "sys.__breakpointhook__"]))

def arm1():
    imp = select.ast("import")
    a = field("names", "alias")
    m = field("name", "identifier")
    return imp.has(a.has(m)).has(m.text.is_(["pdb", "pudb", "ipdb", "debugpy", "ptvsd", "IPython.terminal.embed", "IPython.frontend.terminal.embed", "celery.contrib.rdb"])).keyed(a)

def arm2(branch):
    imp = select.ast("import-from")
    m = field("module", "identifier")
    a = field("names", "alias")
    n = field("name", "identifier")
    base = imp.has(m, a.has(n))
    if branch == 0:
        return base.has(m.text.is_(["pdb", "pudb", "ipdb", "celery.contrib.rdb"]), n.text.is_("set_trace")).keyed(a)
    elif branch == 1:
        return base.has(m.text.is_("ipdb"), n.text.is_("sset_trace")).keyed(a)
    elif branch == 2:
        return base.has(m.text.is_(["IPython.terminal.embed", "IPython.frontend.terminal.embed"]), n.text.is_("InteractiveShellEmbed")).keyed(a)
    elif branch == 3:
        return base.has(m.text.is_("builtins"), n.text.is_("breakpoint")).keyed(a)
    elif branch == 4:
        return base.has(m.text.is_("debugpy"), n.text.is_(["breakpoint", "listen", "wait_for_client"])).keyed(a)
    elif branch == 5:
        return base.has(m.text.is_("ptvsd"), n.text.is_(["break_into_debugger", "wait_for_attach"])).keyed(a)
    else:
        return base.has(m.text.is_("sys"), n.text.is_(["breakpointhook", "__breakpointhook__"])).keyed(a)

def arm3():
    imp = select.ast("import-from")
    a = field("names", "alias")
    n = field("name", "identifier")
    return imp.has(a.has(n)).no(field("module")).has(n.text.is_(["pdb", "pudb", "ipdb", "debugpy", "ptvsd", "breakpoint"])).keyed(a)

QUERY = query(
    [arm0(), arm1()] + [arm2(branch) for branch in range(7)] + [arm3()],
    suppress = suppress(["T100"]),
)
