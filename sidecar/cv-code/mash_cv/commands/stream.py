from mash_cv.core.session import CvSession


def start_stream(session: CvSession, cmd: dict, confirm_retry) -> dict:
    return session.frames.start_stream(cmd, confirm_retry)


def send_touch(session: CvSession, cmd: dict) -> dict:
    return session.frames.send_touch(cmd)


def stop_stream(session: CvSession, cmd: dict) -> dict:
    return session.frames.stop_stream()


def get_frame(session: CvSession, cmd: dict) -> dict:
    return session.frames.get_frame(cmd)


def start_mumu_stream(session: CvSession, cmd: dict) -> dict:
    # Old sidecars reject this verb before any Android startup can run.
    return session.frames.start_stream(dict(cmd, source="mumu"))


def mumu_snapshot(session: CvSession, cmd: dict) -> dict:
    from mash_cv.streaming.mumu import snapshot

    try:
        return snapshot(cmd)
    except Exception as exc:
        return {"ok": False, "error": str(exc)}
