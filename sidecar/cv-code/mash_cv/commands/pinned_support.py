"""Single-snapshot CN support requests. The caller owns all image lifetimes."""

import base64

import cv2
import numpy as np

from mash_cv.core.session import CvSession
from mash_cv.detection.elements import _find_element_by_name
from mash_cv.detection.screen import _detect_screen
from mash_cv.support.pinned import SupportImages, compare_rows, read_names, support_candidates, support_scrollbar
from mash_cv.support.pinned_assets import asset_scores


def _encode(image: np.ndarray | None) -> str:
    if image is None:
        return ""
    ok, encoded = cv2.imencode(".png", image, [cv2.IMWRITE_PNG_COMPRESSION, 1])
    if not ok:
        raise ValueError("could not encode support region")
    return base64.b64encode(encoded).decode("ascii")


def _decode(encoded: str) -> np.ndarray:
    if isinstance(encoded, str):
        try:
            data = base64.b64decode(encoded, validate=True)
            if data.startswith(b"\x89PNG\r\n\x1a\n"):
                image = cv2.imdecode(np.frombuffer(data, np.uint8), cv2.IMREAD_COLOR)
                if image is not None:
                    return image
        except (ValueError, cv2.error):
            pass
    raise ValueError("invalid support PNG")


def _snapshot(session: CvSession, cmd: dict) -> tuple[np.ndarray, str, int]:
    if session.ocr_service.current_server != "CN":
        raise ValueError("pinned support is only available on CN")
    after = cmd.get("afterFrameId")
    cursor = cmd.get("afterStreamId")
    if after is not None or cursor is not None:
        if type(after) is not int or after < 0 or not isinstance(cursor, str) or not cursor:
            raise ValueError("expected afterStreamId and afterFrameId")
    if cmd.get("imagePath"):
        if after is not None:
            raise ValueError("offline image cannot confirm a newer support frame")
        image, error = session.frames.load_frame(cmd)
        if image is None:
            raise ValueError(error)
        return image, "image", 0
    stream = session.frames.stream
    if stream is None:
        raise ValueError("no frame available: stream not started")
    image, metadata = stream.get_latest_snapshot()
    if after is not None:
        if metadata and metadata["streamId"] != cursor:
            raise ValueError("support stream changed")
        if not metadata or metadata["frameId"] <= after:
            image, metadata = stream.wait_for_new_snapshot(after, .35)
    if not stream.is_alive():
        raise ValueError(stream.stopped_error)
    if image is None or not metadata or not metadata.get("streamId") or metadata.get("frameId") is None:
        raise ValueError("no frame available for support selection")
    if after is not None and (metadata["streamId"] != cursor or metadata["frameId"] <= after):
        raise ValueError("stale support frame")
    return image, metadata["streamId"], metadata["frameId"]


def _page(session: CvSession, image: np.ndarray) -> dict:
    def probe(name):
        return _find_element_by_name(
            session.ocr_service, session.settings, session.store, image, "SupportSelect", name
        )

    screen = _detect_screen(session.settings, session.store, image, ["SupportSelect"])["screen"]
    confirm = probe("dialog_refresh_support")["found"]
    if confirm:
        screen = "SupportRefreshConfirm"
    elif screen == "SupportSelect" and probe("dialog_extra_class_filter")["found"]:
        screen = "Unknown"
    active = screen == "SupportSelect"
    return {
        "screen": screen,
        "refreshConfirm": confirm,
        "refreshAvailable": active and probe("refresh_available")["found"],
        "scrollbar": support_scrollbar(session.store, image, probe) if active else {
            "thumbStart": None, "thumbEnd": None, "atTop": False, "atBottom": False,
        },
    }


def _rows(session: CvSession, cmd: dict, *, capture: bool) -> dict:
    try:
        image, stream_id, frame_id = _snapshot(session, cmd)
        page = _page(session, image)
        reply = {**page, "streamId": stream_id, "frameId": frame_id, "rows": []}
        if page["screen"] != "SupportSelect":
            return reply
        rows = support_candidates(session.store, image)
        if capture:
            for row, labels in zip(rows, read_names(session.ocr_service, rows), strict=True):
                reply["rows"].append({
                    **labels,
                    "anchor": row.anchor,
                    "previewPng": _encode(row.preview),
                    "avatarPng": _encode(row.avatar),
                    "classPng": _encode(row.class_icon),
                    "reference": {key: _encode(value) for key, value in vars(row.images).items()}
                    if row.can_capture_reference() else None,
                })
        else:
            reference = cmd.get("reference")
            if not isinstance(reference, dict):
                raise ValueError("missing pinned support reference")
            images = SupportImages(**{key: _decode(reference.get(key)) for key in ("master", "portrait", "name", "np")})
            reply["rows"] = compare_rows(images, rows)
        # A decoder can fail while processing the frame.
        stream = session.frames.stream
        if not cmd.get("imagePath") and (stream is None or not stream.is_alive()):
            raise ValueError("support stream disconnected")
        return reply
    except (ValueError, cv2.error) as error:
        return {"rows": [], "error": str(error)}


def capture_support_candidates(session: CvSession, cmd: dict) -> dict:
    return _rows(session, cmd, capture=True)


def match_pinned_support(session: CvSession, cmd: dict) -> dict:
    return _rows(session, cmd, capture=False)


def compare_pinned_support_assets(session: CvSession, cmd: dict) -> dict:
    try:
        if session.ocr_service.current_server != "CN":
            raise ValueError("pinned support is only available on CN")
        result = {}
        for key, image, field in (("faces", "avatarPng", "faceScores"), ("classes", "classPng", "classScores")):
            paths = cmd.get(key, [])
            if not isinstance(paths, list) or not all(isinstance(path, str) for path in paths):
                raise ValueError(f"expected a list of {key}")
            crop = _decode(cmd[image]) if cmd.get(image) else None
            result[field] = asset_scores(crop, paths, is_class=key == "classes")
        return result
    except (ValueError, cv2.error) as error:
        return {"error": str(error)}
