def validate_events(events: list, width: int, height: int, source: str = 'scrcpy') -> None:
    if not (0 < width <= 65535 and 0 < height <= 65535):
        raise ValueError("invalid video dimensions")
    if not isinstance(events, list) or not 2 <= len(events) <= 604:
        raise ValueError(f"expected a complete {source} gesture")
    previous = 0
    for index, event in enumerate(events):
        if not isinstance(event, dict):
            raise ValueError("invalid touch event")
        action, x, y, at_ms = (event.get(key) for key in ("action", "x", "y", "atMs"))
        if any(type(value) is not int for value in (action, x, y, at_ms)):
            raise ValueError("touch event fields must be integers")
        expected = 0 if index == 0 else 1 if index == len(events) - 1 else 2
        if action != expected or not (0 <= x < width and 0 <= y < height):
            raise ValueError("invalid contact sequence or coordinates")
        if not previous <= at_ms <= 60_000 or (index == 0 and at_ms != 0):
            raise ValueError("invalid touch schedule")
        previous = at_ms
