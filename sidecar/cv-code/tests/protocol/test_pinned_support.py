"""Cross-process replay and same-publication tests for pinned support."""

import base64

import cv2
import numpy as np
import pytest

from mash_cv.commands.pinned_support import capture_support_candidates, match_pinned_support
from mash_cv.streaming.protocol import FrameBuffer

from ..cv_helpers import _load_cn_support_templates
from ..paths import REPO_ROOT, SCREENSHOTS, SERVERS
from .test_contract import exchange

FIRST = str(SCREENSHOTS / "support/cn_score_40_62.png")
SECOND = str(SCREENSHOTS / "support/cn_score_62_1.png")
CONFIG = [
    {"cmd": "set_server", "server": "CN"},
    {"cmd": "load_config", "path": str(SERVERS / "shared/cv.json")},
    {"cmd": "load_config", "path": str(SERVERS / "cn/cv.json"), "merge": True},
    {"cmd": "load_templates", "dir": str(SERVERS / "shared/templates"), "keyPrefix": "shared"},
    {"cmd": "load_templates", "dir": str(SERVERS / "cn/templates"), "append": True},
]


def test_capture_and_independent_process_match_original_pixels():
    capture = {"cmd": "capture_support_candidates", "imagePath": FIRST, "id": 41}
    not_cn, *_, result = exchange(capture, *CONFIG, capture)
    assert not_cn["rows"] == [] and "CN" in not_cn["error"]
    assert result["id"] == 41 and result["screen"] == "SupportSelect"
    assert result["streamId"] == "image" and result["frameId"] == 0
    assert result["refreshAvailable"] and not result["refreshConfirm"]
    scrollbar = result["scrollbar"]
    assert scrollbar["thumbStart"]["y"] < scrollbar["thumbEnd"]["y"]
    assert not scrollbar["atTop"] and not scrollbar["atBottom"]
    other, selected, clipped = result["rows"]
    assert clipped["reference"] is None
    assert other["masterName"] != selected["masterName"] == "拉拉あ"
    assert selected["servantName"] == "娄希" and "极星天球壳循环" in selected["npName"]
    assert set(selected["reference"]) == {"master", "portrait", "name", "np"}
    for encoded in [selected["previewPng"], selected["avatarPng"], *selected["reference"].values()]:
        assert base64.b64decode(encoded, validate=True).startswith(b"\x89PNG\r\n\x1a\n")
    # The next process has neither the previous frame nor its OCR service.
    match = {"cmd": "match_pinned_support", "imagePath": SECOND, "id": 42, "reference": selected["reference"]}
    classes = REPO_ROOT / "src-tauri/resources/images/class"
    compare = {
        "cmd": "compare_pinned_support_assets", "id": 43,
        "avatarPng": selected["avatarPng"], "classPng": selected["classPng"],
        "classes": [str(classes / "silver_berserker.png")], "faces": [str(classes / "missing.png")],
    }
    *_, found, assets, changed, no_reference = exchange(
        *CONFIG, match, compare, {"cmd": "set_server", "server": "TW"}, match,
    )
    assert found["id"] == 42 and found["screen"] == "SupportSelect"
    first, second, edge = found["rows"]
    assert set(first["anchor"]) == {"x", "y", "w", "h"}
    assert first["anchor"]["y"] < selected["anchor"]["y"]
    assert len(first["signature"]) == 256
    assert all(first[f"{kind}Score"] >= .9 for kind in ("master", "portrait", "name", "np"))
    assert second["masterScore"] < .8 and second["portraitScore"] > .95
    assert edge["portraitScore"] is None and not edge["signature"]
    assert assets["id"] == 43 and assets["classScores"][0] > .75 and assets["faceScores"] == [None]
    assert changed["server"] == "TW" and no_reference["rows"] == [] and no_reference["error"]


def test_capture_keeps_preview_when_header_obscures_grand_badge(tmp_path):
    image = cv2.imread(str(SCREENSHOTS / "support/cn_grand_bond.png"))
    image = cv2.resize(image, (1920, 1080), interpolation=cv2.INTER_AREA)
    # Scroll Beni-Enma's button from y=769 to y=262. Her name is still
    # visible, but the header hides part of the Grand layout marker.
    image[260:556] = image[767:1063]
    image[556:1063] = 0
    path = tmp_path / "cn_grand_clipped.png"
    path.write_bytes(cv2.imencode(".png", image)[1].tobytes())
    *_, capture = exchange(*CONFIG, {"cmd": "capture_support_candidates", "imagePath": str(path)})
    row, = capture["rows"]
    assert row["anchor"]["y"] == 262 / 1080
    assert row["reference"] is None
    preview = cv2.imdecode(np.frombuffer(base64.b64decode(row["previewPng"]), np.uint8), cv2.IMREAD_COLOR)
    assert np.array_equal(preview, image[260:506, 67:1813])


def test_errors_and_dialog_cannot_return_a_target_or_expose_images():
    cmd = {"cmd": "match_pinned_support", "imagePath": SECOND, "id": 1}
    invalid = {"master": "invalid-pixel-data"}
    *_, disconnected, missing, bad, unreadable, dialog, wrong_page, invalid_asset, ping = exchange(
        *CONFIG,
        {"cmd": "capture_support_candidates"},
        cmd,
        {**cmd, "reference": invalid},
        {**cmd, "imagePath": str(SCREENSHOTS / "missing.png")},
        {**cmd, "imagePath": str(SCREENSHOTS / "support/cn_extra_class_filter.png")},
        {**cmd, "imagePath": str(SCREENSHOTS / "battle/scene/cn_wave_counter.png")},
        {"cmd": "compare_pinned_support_assets", "avatarPng": invalid["master"]},
        {"cmd": "ping"},
    )
    for result in (disconnected, missing, bad, unreadable):
        assert result["rows"] == [] and result["error"]
    for result in (dialog, wrong_page):
        assert result["screen"] == "Unknown" and not result["rows"] and not result["refreshAvailable"]
    assert bad["id"] == 1 and invalid["master"] not in bad["error"]
    assert invalid["master"] not in invalid_asset["error"]
    assert ping["ok"]


class Stream(FrameBuffer):
    source = "scrcpy"
    stopped_error = "decoder exited"

    def __init__(self):
        super().__init__()
        self.active = True
        self._publish_frame(cv2.imread(FIRST))

    def stop(self):
        self.active = False

    def is_alive(self):
        return self.active


@pytest.fixture
def live(cv_session, monkeypatch):
    _load_cn_support_templates(cv_session)
    cv_session.ocr_service.set_server("CN")
    cv_session.settings.load_config(str(SERVERS / "shared/cv.json"))
    cv_session.settings.load_config(str(SERVERS / "cn/cv.json"), merge=True)
    stream = Stream()
    cv_session.frames.stream = stream
    monkeypatch.setattr(cv_session.ocr_service, "get_ocr", lambda: None)
    capture = capture_support_candidates(cv_session, {})
    assert capture["frameId"] == 1
    row = capture["rows"][1]
    assert row["masterName"] == "" and row["reference"] is not None
    return cv_session, stream, {
        "reference": row["reference"],
        "afterStreamId": capture["streamId"],
        "afterFrameId": capture["frameId"],
    }


def test_top_edge_only_limits_manual_capture(live):
    session, stream, _ = live
    image = cv2.imread(FIRST)
    reference = capture_support_candidates(session, {})["rows"][0]["reference"]
    for y in (285, 286):
        # Move the first ordinary row up from y=301. All four matching
        # regions are visible on both sides of the manual capture boundary.
        delta = 301 - y
        moved = image.copy()
        moved[260:1063 - delta] = image[260 + delta:1063]
        stream._publish_frame(moved)
        first, second, _ = capture_support_candidates(session, {})["rows"]
        assert first["anchor"]["y"] == y / 1080
        assert (first["reference"] is not None) == (y == 286)
        assert second["reference"] is not None
        match = match_pinned_support(session, {"reference": reference})["rows"][0]
        assert match["anchor"] == first["anchor"]
        assert all(match[f"{kind}Score"] >= .9 for kind in ("master", "portrait", "name", "np"))


def test_new_frame_required_and_no_result_after_disconnect_or_replacement(live, monkeypatch):
    session, stream, request = live
    replay = match_pinned_support(session, {**request, "imagePath": SECOND})
    assert replay["rows"] == [] and "offline" in replay["error"]
    monkeypatch.setattr(stream, "wait_for_new_snapshot", lambda *_: stream.get_latest_snapshot())
    same = match_pinned_support(session, request)
    assert same["rows"] == [] and "stale" in same["error"]
    stream._publish_frame(cv2.imread(SECOND))
    fresh = match_pinned_support(session, request)
    assert fresh["streamId"] == request["afterStreamId"] and fresh["frameId"] == 2
    assert fresh["rows"][0]["masterScore"] > .9
    stream.stop()
    dead = match_pinned_support(session, request)
    assert dead["rows"] == [] and stream.stopped_error in dead["error"]
    session.frames.stream = Stream()
    replaced = match_pinned_support(session, request)
    assert replaced["rows"] == [] and "stream changed" in replaced["error"]


def test_refresh_dialog_covers_live_support_rows(live):
    session, stream, request = live
    image = cv2.imread(FIRST)
    key = "screen_support/dialog_refresh_support"
    title = session.store.scale_static_template_for_image(session.store.get_template(key), image, key)
    h, w = title.shape
    left = (image.shape[1] - w) // 2
    top = round(image.shape[0] * .19) - h // 2
    image[top:top + h, left:left + w] = cv2.cvtColor(title, cv2.COLOR_GRAY2BGR)
    stream._publish_frame(image)
    result = match_pinned_support(session, request)
    assert result["screen"] == "SupportRefreshConfirm" and result["refreshConfirm"]
    assert not result["rows"] and not result["refreshAvailable"]


def test_ocr_delay_cannot_mix_one_publication_with_the_next(live, monkeypatch):
    session, stream, request = live

    def advance_stream():
        stream._publish_frame(cv2.imread(SECOND))
        raise RuntimeError("no OCR")

    monkeypatch.setattr(session.ocr_service, "get_ocr", advance_stream)
    capture = capture_support_candidates(session, {})
    assert capture["frameId"] == 1 and stream.get_latest_snapshot()[1]["frameId"] == 2
    assert capture["rows"][1]["reference"] == request["reference"]
    assert capture["rows"][1]["servantName"] == ""
    assert capture["scrollbar"]["thumbStart"]["y"] == pytest.approx(.408, abs=.002)
    assert np.array_equal(stream.get_latest_bgr(), cv2.imread(SECOND))
