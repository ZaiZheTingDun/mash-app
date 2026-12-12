from mash_cv.core.session import CvSession


def start_stream(session: CvSession, cmd: dict, confirm_retry) -> dict:
    return session.frames.start_stream(cmd, confirm_retry)


def scrcpy_touch(session: CvSession, cmd: dict) -> dict:
    return session.frames.scrcpy_touch(cmd)


def stop_stream(session: CvSession, cmd: dict) -> dict:
    return session.frames.stop_stream()


def get_frame(session: CvSession, cmd: dict) -> dict:
    return session.frames.get_frame(cmd)
