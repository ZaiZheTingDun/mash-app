import time
from typing import Optional

from mash_cv.core.geometry import DEFAULT_REGION
from mash_cv.core.session import CvSession
from mash_cv.enhancement.craft_essence import (
    _read_craft_essence_grid,
    _read_craft_essence_main_target,
)
from mash_cv.enhancement.current_level import read_current_level
from mash_cv.enhancement.grid import _find_item_grid
from mash_cv.enhancement.levels import (
    LEVEL_DIGIT_BRIGHT_THRESHOLD,
    LEVEL_DIGIT_MIN_SCORE,
    LEVEL_DIGIT_TEMPLATE_PREFIX,
    LEVEL_DIGIT_TEMPLATE_SUFFIX,
    _read_level_digits,
)
from mash_cv.enhancement.servant import _find_enhancement_servant_grid


def read_level_digits(session: CvSession, cmd: dict) -> dict:
    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {"found": False, "current": None, "max": None, "text": "", "error": err}
    return _read_level_digits(
        session.store,
        img,
        cmd.get("region", DEFAULT_REGION),
        bool(cmd.get("debug", False)),
        prefix=str(cmd.get("templatePrefix", LEVEL_DIGIT_TEMPLATE_PREFIX)),
        suffix=str(cmd.get("templateSuffix", LEVEL_DIGIT_TEMPLATE_SUFFIX)),
        bright_threshold=int(cmd.get("brightThreshold", LEVEL_DIGIT_BRIGHT_THRESHOLD)),
        min_score=float(cmd.get("minScore", LEVEL_DIGIT_MIN_SCORE)),
    )


def read_grid(session: CvSession, cmd: dict) -> dict:
    action = cmd["cmd"]
    deadline = time.monotonic() + float(cmd.get("retrySeconds", 0.0))
    interval = float(cmd.get("retryIntervalSeconds", 0.15))
    attempts = 0
    last_result: Optional[dict] = None
    frame_ms: Optional[float] = None
    while True:
        frame_started = time.monotonic()
        img, err = session.frames.load_frame(cmd)
        if frame_ms is None:
            frame_ms = (time.monotonic() - frame_started) * 1000.0
        attempts += 1
        if img is None:
            return {"found": False, "error": err}
        if action == "find_item_grid":
            last_result = _find_item_grid(session.store, img, cmd)
        elif action == "read_craft_essence_grid":
            last_result = _read_craft_essence_grid(session.ocr_service, session.store, img, cmd)
        else:
            last_result = _find_enhancement_servant_grid(
                session.store, img, cmd, server=session.ocr_service.current_server
            )
        last_result["diagnostics"]["attempts"] = attempts
        if (
            cmd.get("timings")
            and frame_ms is not None
            and isinstance(last_result.get("diagnostics"), dict)
        ):
            timings = last_result["diagnostics"].get("timings") or {}
            timings["frameMs"] = round(frame_ms, 1)
            last_result["diagnostics"]["timings"] = timings
        if last_result["diagnostics"].get("anchorCount", 0) > 0:
            return last_result
        if (
            "imagePath" in cmd
            or last_result["diagnostics"].get("gridSkipped")
            or time.monotonic() >= deadline
        ):
            # ``gridSkipped`` callers never produce anchors, so the retry
            # window would just re-run the same direct search for up to a
            # second. Reply with the first result.
            return last_result
        time.sleep(max(0.02, interval))


def read_craft_essence_main_target(session: CvSession, cmd: dict) -> dict:
    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {"found": False, "error": err}
    return _read_craft_essence_main_target(session.ocr_service, img)


def read_enhancement_current_level(session: CvSession, cmd: dict) -> dict:
    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {"found": False, "current": None, "text": "", "error": err}
    ocr = session.ocr_service.get_ocr()
    if ocr is None:
        return {"found": False, "current": None, "text": "", "error": "RapidOCR not available"}
    return read_current_level(img, ocr.text_recognizer, cmd.get("region"))
