def valid_history(history: bool) -> bool:
    """A scan must explicitly choose between the working tree and history."""
    return isinstance(history, bool)
