"""Battle dialog recognition against full game captures."""

import cv2
import pytest

from mash_cv.detection.elements import _find_element_by_name

from ..paths import SCREENSHOTS, SERVERS


ACTIONS = SCREENSHOTS / "battle/actions"


def load_battle(session, server):
    for name in ("shared", server):
        local = name != "shared"
        root = SERVERS / name
        session.store.load_templates(str(root / "templates"), append=local, key_prefix="" if local else "shared")
        assert session.settings.load_config(str(root / "cv.json"), merge=local)["ok"]


@pytest.mark.parametrize("width", [1280, 1600, 1920, 2560])
@pytest.mark.parametrize("server,filename,expected", [
    ("cn", "cn_spell_target.png", True),
    ("cn", "cn_spell_np_confirm.png", False),
    ("jp", "select.png", True),
    ("jp", "jp_order_change_confirm.png", False),
])
def test_localized_target_title(cv_session, server, filename, expected, width):
    load_battle(cv_session, server)
    image = cv2.imread(str(ACTIONS / filename))
    image = cv2.resize(image, (width, width * 9 // 16), interpolation=cv2.INTER_AREA)
    for frame in (image, cv2.imdecode(cv2.imencode(".jpg", image, [cv2.IMWRITE_JPEG_QUALITY, 70])[1], 1)):
        match = _find_element_by_name(
            cv_session.ocr_service, cv_session.settings, cv_session.store, frame, "Battle", "target_picker_title"
        )
        assert "error" not in match
        assert match["found"] is expected, match
