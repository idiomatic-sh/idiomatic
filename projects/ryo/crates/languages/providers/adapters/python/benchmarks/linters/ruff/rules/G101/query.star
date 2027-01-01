load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    k = field("keys", "constant")
    return select.ast("keyword").has(parent("call-arguments").has(parent("call").has(f)), field("arg", "identifier", text = "extra"), field("value", "dict").has(k.has(child("string-part"))).first()).has(f.qualified_name.is_(["logging.debug", "logging.info", "logging.warn", "logging.warning", "logging.error", "logging.critical", "logging.exception", "logging.log", "logging.Logger.debug", "logging.Logger.info", "logging.Logger.warn", "logging.Logger.warning", "logging.Logger.error", "logging.Logger.critical", "logging.Logger.exception", "logging.Logger.log"]), k.string_decoded.is_(["args", "asctime", "created", "exc_info", "exc_text", "filename", "funcName", "levelname", "levelno", "lineno", "module", "msecs", "message", "msg", "name", "pathname", "process", "processName", "relativeCreated", "stack_info", "thread", "threadName"])).emit(k)

def arm1():
    m = field("func", "attribute")
    recv = field("value", ["name", "attribute"])
    k = field("keys", "constant")
    return select.ast("keyword").has(parent("call-arguments").has(parent("call").has(m.has(recv.first()))), field("arg", "identifier", text = "extra"), field("value", "dict").has(k.has(child("string-part"))).first()).has(m.static_name.is_(["debug", "info", "warn", "warning", "error", "critical", "exception", "log"]), recv.static_name.matches(r"(?:^log|logger$|logging$|^LOG|LOGGER$|LOGGING$)"), k.string_decoded.is_(["args", "asctime", "created", "exc_info", "exc_text", "filename", "funcName", "levelname", "levelno", "lineno", "module", "msecs", "message", "msg", "name", "pathname", "process", "processName", "relativeCreated", "stack_info", "thread", "threadName"])).emit(k)

def arm2():
    dkw = select.ast("keyword")
    df = field("func", ["name", "attribute"])
    f = field("func", ["name", "attribute"])
    return dkw.has(parent("call-arguments").has(parent("call").has(df, parent("keyword").has(parent("call-arguments").has(parent("call").has(f)), field("arg", "identifier", text = "extra")))), field("arg", "identifier")).has(f.qualified_name.is_(["logging.debug", "logging.info", "logging.warn", "logging.warning", "logging.error", "logging.critical", "logging.exception", "logging.log", "logging.Logger.debug", "logging.Logger.info", "logging.Logger.warn", "logging.Logger.warning", "logging.Logger.error", "logging.Logger.critical", "logging.Logger.exception", "logging.Logger.log"]), df.qualified_name.is_("builtins.dict"), dkw.static_name.is_(["args", "asctime", "created", "exc_info", "exc_text", "filename", "funcName", "levelname", "levelno", "lineno", "module", "msecs", "message", "msg", "name", "pathname", "process", "processName", "relativeCreated", "stack_info", "thread", "threadName"]))

def arm3():
    dkw = select.ast("keyword")
    df = field("func", ["name", "attribute"])
    m = field("func", "attribute")
    recv = field("value", ["name", "attribute"])
    return dkw.has(parent("call-arguments").has(parent("call").has(df, parent("keyword").has(parent("call-arguments").has(parent("call").has(m.has(recv.first()))), field("arg", "identifier", text = "extra")))), field("arg", "identifier")).has(m.static_name.is_(["debug", "info", "warn", "warning", "error", "critical", "exception", "log"]), recv.static_name.matches(r"(?:^log|logger$|logging$|^LOG|LOGGER$|LOGGING$)"), df.qualified_name.is_("builtins.dict"), dkw.static_name.is_(["args", "asctime", "created", "exc_info", "exc_text", "filename", "funcName", "levelname", "levelno", "lineno", "module", "msecs", "message", "msg", "name", "pathname", "process", "processName", "relativeCreated", "stack_info", "thread", "threadName"]))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["G101"]),
)
