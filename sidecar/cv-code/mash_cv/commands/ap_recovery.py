"""One immutable AP snapshot per request, including the post-decision screen."""

from mash_cv.core.session import CvSession
from mash_cv.detection.ap_recovery import probe_controls
from mash_cv.detection.screen import _detect_screen


def probe_ap_recovery(session: CvSession, cmd: dict) -> dict:
    stream = session.frames.stream
    if cmd.get("imagePath") or stream is None:
        img, err = session.frames.load_frame(cmd)
        if img is None:
            return {"error": err, "frame": None}
        info = {"source": "image"}
    else:
        cursor = stream.frame_cursor()
        after = cmd.get("after")
        if after and after["streamId"] == cursor["streamId"]:
            img, info = stream.wait_for_new_snapshot(after["frameId"], .1)
        else:
            img, info = stream.get_latest_snapshot()
        if img is None:
            if not stream.is_decoder_alive():
                return {"frame": None, "error": "scrcpy decoder thread stopped (stream is dead)"}
            return {"frame": None}

    title = _detect_screen(session.settings, session.store, img, ["APRecovery"])
    controls = probe_controls(session.store, img, cmd, title["screen"] == "APRecovery")
    if cmd.get("checkExit") and controls["view"] == "unknown":
        controls["screen"] = _detect_screen(
            session.settings, session.store, img, cmd.get("screenNames")
        )["screen"]
    return {"frame": info, **controls}
