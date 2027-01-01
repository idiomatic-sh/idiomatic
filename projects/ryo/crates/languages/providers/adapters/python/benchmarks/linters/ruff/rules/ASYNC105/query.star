load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(f).no(parent("await")).has(f.qualified_name.is_(["trio.aclose_forcefully", "trio.lowlevel.cancel_shielded_checkpoint", "trio.lowlevel.checkpoint", "trio.lowlevel.checkpoint_if_cancelled", "trio.lowlevel.open_process", "trio.lowlevel.permanently_detach_coroutine_object", "trio.lowlevel.reattach_detached_coroutine_object", "trio.lowlevel.temporarily_detach_coroutine_object", "trio.lowlevel.wait_readable", "trio.lowlevel.wait_task_rescheduled", "trio.lowlevel.wait_writable", "trio.open_file", "trio.open_ssl_over_tcp_listeners", "trio.open_ssl_over_tcp_stream", "trio.open_tcp_listeners", "trio.open_tcp_stream", "trio.open_unix_socket", "trio.run_process", "trio.serve_listeners", "trio.serve_ssl_over_tcp", "trio.serve_tcp", "trio.sleep", "trio.sleep_forever"]))

QUERY = query(
    arm0(),
    suppress = suppress(["ASYNC105"]),
)
