load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(f).has(f.qualified_name.is_(["logging.debug", "logging.info", "logging.warn", "logging.warning", "logging.error", "logging.critical", "logging.log", "logging.exception"]))

QUERY = query(
    arm0(),
    suppress = suppress(["LOG015"]),
)
