"""Friend-point summon template and task-local home reference regressions."""

from pathlib import Path

import cv2
import numpy as np
import pytest

import mash_cv
from mash_cv import cv as cv_module


REPO_ROOT = Path(__file__).resolve().parents[3]
CN_RESOURCES = REPO_ROOT / "src-tauri" / "resources" / "servers" / "cn"
FIXTURES = Path(__file__).with_name("test_data") / "screenshots" / "friend_point_summon"
CONFIRMATION_ELEMENT = "dialog_grand_summon_friends_point_confirmation"


@pytest.fixture(autouse=True)
def _clear_cv_template_state():
    """Keep production config/template mutations isolated from other modules."""
    mash_cv.templates.clear()
    mash_cv._set_config({"screens": {}})
    cv_module.static_template_keys.clear()
    cv_module.template_dirs.clear()
    cv_module.templates_dir = None
    yield
    mash_cv.templates.clear()
    mash_cv._set_config({"screens": {}})
    cv_module.static_template_keys.clear()
    cv_module.template_dirs.clear()
    cv_module.templates_dir = None


def _load_cn_resources():
    assert mash_cv._load_templates(str(CN_RESOURCES / "templates"))["ok"]
    assert mash_cv._load_config(str(CN_RESOURCES / "cv.json"))["ok"]


def _fill_normalized_rect(image, rect, value=0):
    height, width = image.shape[:2]
    x, y, w, h = rect
    image[
        round(y * height) : round((y + h) * height),
        round(x * width) : round((x + w) * width),
    ] = value


@pytest.mark.parametrize("scale", [1.0, 5 / 6, 2 / 3])
@pytest.mark.parametrize(
    "change", ["balance_and_date", "other_banner", "other_title", "covered"]
)
def test_task_home_reference_matches_identity_not_dynamic_fields(tmp_path, scale, change):
    source = FIXTURES / "home_limited.png"
    frame = cv2.imread(str(source))
    assert frame is not None
    frame = cv2.resize(frame, (round(1920 * scale), round(1080 * scale)))
    reference = tmp_path / "reference.jpg"
    cv2.imwrite(str(reference), frame, [cv2.IMWRITE_JPEG_QUALITY, 90])
    current = frame.copy()
    regions = [(0.39, 0.505, 0.23, 0.09), (0.40, 0.20, 0.25, 0.23)]
    changes = {
        "balance_and_date": [(0.59, 0.03, 0.17, 0.06), (0.38, 0.615, 0.25, 0.04)],
        "other_banner": [regions[1]],
        "other_title": [regions[0]],
        "covered": [(0.2, 0.15, 0.6, 0.7)],
    }
    for rect in changes[change]:
        _fill_normalized_rect(current, rect, value=50)
    image = tmp_path / "current.jpg"
    cv2.imwrite(str(image), current, [cv2.IMWRITE_JPEG_QUALITY, 85])

    matches = []
    for x, y, w, h in regions:
        result = cv_module._handle_find_region_command(
            {
                "imagePath": str(image),
                "templatePath": str(reference),
                "templateCrop": {"x": x, "y": y, "w": w, "h": h},
                "region": {
                    "x": x - 0.005,
                    "y": y - 0.005,
                    "w": w + 0.01,
                    "h": h + 0.01,
                },
                "threshold": 0.90,
            }
        )
        assert "error" not in result
        matches.append(result["found"])
    assert all(matches) == (change == "balance_and_date")


@pytest.mark.parametrize(
    ("element", "raw_roi", "padded_roi"),
    [
        (
            "screen_grand_summon",
            (0.822, 0.005, 0.172, 0.082),
            (0.802, 0.0, 0.198, 0.107),
        ),
        (
            "text_grand_summon_friends_point",
            (0.423, 0.502, 0.156, 0.095),
            (0.403, 0.482, 0.196, 0.135),
        ),
        (
            CONFIRMATION_ELEMENT,
            (0.4, 0.6, 0.198, 0.077),
            (0.35, 0.55, 0.3, 0.18),
        ),
        (
            "button_grand_summon_friends_point_continue_100",
            (0.520, 0.909, 0.154, 0.051),
            (0.500, 0.889, 0.194, 0.091),
        ),
    ],
)
def test_friend_point_summon_elements_use_padded_roi_across_resolutions(
    element, raw_roi, padded_roi
):
    _load_cn_resources()
    spec = cv_module._find_named_target(
        cv_module.config["screens"]["FriendPointSummon"],
        element,
    )
    assert spec is not None
    assert spec["region"] == {
        "x": padded_roi[0],
        "y": padded_roi[1],
        "w": padded_roi[2],
        "h": padded_roi[3],
    }
    assert spec["templateReferenceWidth"] == 1920

    template = cv_module._get_template(spec["template"])
    frame = np.zeros((1080, 1920, 3), dtype=np.uint8)
    x = round(raw_roi[0] * 1920)
    y = round(raw_roi[1] * 1080)
    template_bgr = cv2.cvtColor(template, cv2.COLOR_GRAY2BGR)
    frame[y : y + template.shape[0], x : x + template.shape[1]] = template_bgr

    for candidate in (
        frame,
        cv2.resize(frame, (1280, 720), interpolation=cv2.INTER_AREA),
        cv2.resize(frame, (1600, 896), interpolation=cv2.INTER_AREA),
    ):
        result = cv_module._find_element_by_name(
            candidate,
            "FriendPointSummon",
            element,
        )
        assert result["found"], (element, candidate.shape, result)


@pytest.mark.parametrize("variant", ["limited", "regular"])
@pytest.mark.parametrize("scale", [1.0, 5 / 6, 2 / 3])
@pytest.mark.parametrize("remove_text", [False, True])
def test_friend_point_confirmation_uses_auto_burn_button(variant, scale, remove_text):
    """Production config identifies full dialogs without depending on changing text."""
    _load_cn_resources()
    frame = cv2.imread(str(FIXTURES / f"confirmation_{variant}.png"))
    assert frame is not None
    assert frame.shape[:2] == (1080, 1920)
    if remove_text:
        # Remove all changing text above the button, including the FP amount.
        _fill_normalized_rect(frame, (0.20, 0.13, 0.60, 0.45))

    candidate = cv2.resize(
        frame,
        (round(1920 * scale), round(1080 * scale)),
        interpolation=cv2.INTER_AREA,
    )
    result = cv_module._find_element_by_name(
        candidate, "FriendPointSummon", CONFIRMATION_ELEMENT
    )
    assert result["found"], (variant, scale, remove_text, result)

    # Other confirmation buttons and dialog text are insufficient.
    _fill_normalized_rect(frame, (0.38, 0.59, 0.24, 0.13))
    candidate = cv2.resize(
        frame,
        (round(1920 * scale), round(1080 * scale)),
        interpolation=cv2.INTER_AREA,
    )
    result = cv_module._find_element_by_name(
        candidate, "FriendPointSummon", CONFIRMATION_ELEMENT
    )
    assert not result["found"], (variant, scale, result)


@pytest.mark.parametrize("height", [1080, 864, 720])
def test_inventory_observations(height):
    from mash_cv.friend_inventory import read_inventory
    _load_cn_resources()

    def frame(name):
        source = cv2.imread(str(FIXTURES / f"inventory_{name}.jpg"))
        return cv2.resize(source, (round(height * 20 / 9), height), interpolation=cv2.INTER_AREA)

    def read(name):
        return read_inventory(frame(name), cv_module._get_template)

    for source, page in (("menu", "navigation"), ("shop", "shop"), ("upgrade", "enhance"),
                         ("cemain", "ce"), ("fp", "notice"), ("fphome", "pool")):
        assert read(source)["page"] == page
    assert read("fphome")["free"]
    assert read("sell")["clear"] and not read("sell")["selected"]
    assert read("selected")["selected"] and not read("selected")["clear"]
    assert read("filtered")["filtered"] and read("filtered")["empty"]
    assert not read("sell")["filtered"]
    assert read("filter_on")["stars"] == [True, False, False, False, False]
    assert read("filter_on")["classes"] == [False] * 15
    assert read("filter_type_on")["kinds"] == [False, True, False]
    assert read("warn") == dict(page="confirm", gold=True, warning=False)
    extra = frame("warn")
    extra[round(height*.73):round(height*.76), round(height*.65):round(height*.7)] = (0, 0, 255)
    assert read_inventory(extra, cv_module._get_template)["warning"]
    # A partial dialog must never be enough to authorize a sale.
    extra[round(height*.82):] = 0
    assert read_inventory(extra, cv_module._get_template)["page"] != "confirm"
    # Dialog alignment at 16:9 is independent of the width of the HUD.
    center = frame("filter_type_on")
    pad = round((center.shape[1] - height * 16 / 9) / 2)
    assert read_inventory(center[:, pad:-pad], cv_module._get_template)["kinds"] == [False, True, False]


@pytest.mark.parametrize("height", [1080, 900, 864, 720])
def test_servant_sale_list_with_lower_decide_button(height):
    _load_cn_resources()
    source = cv2.imread(str(FIXTURES / "inventory_sale_16x9.jpg"))

    def read(image):
        frame = cv2.resize(image, (round(height * 16 / 9), height), interpolation=cv2.INTER_AREA)
        return cv_module.read_inventory(frame, cv_module._get_template)

    view = read(source)
    assert view["page"] == "sale"
    assert view["filtered"] and view["clear"] and not view["selected"]
    assert view["button"]["x"] == pytest.approx(1472 / 1920, abs=.01)
    assert view["decide"]["x"] == pytest.approx(1732 / 1920, abs=.01)
    assert view["decide"]["y"] == pytest.approx(1002 / 1080, abs=.006)

    missing_decide = source.copy()
    missing_decide[935:, 1540:] = 0
    assert read(missing_decide)["page"] == "unknown"  # Retry, not a wrong-tab error.
    for region in (np.s_[330:470, :101], np.s_[:125, 1530:]):
        obscured = source.copy()
        obscured[region] = 0
        assert read(obscured)["page"] != "sale"

    # A disabled button by itself is insufficient to establish an empty selection.
    source[135:245, 1200:1370] = 0
    unreadable = read(source)
    assert not unreadable["clear"] and not unreadable["selected"]


@pytest.mark.parametrize("height", [1080, 900, 864, 720])
def test_sale_selection_distinguishes_zero_from_similar_counts(height):
    _load_cn_resources()
    # 6/999 shares most pixels with 0/999 and 10/999 contains it as a suffix.
    for count, selected in [("16x9", False), ("one", True), ("six", True), ("ten", True), ("seventy", True)]:
        image = cv2.imread(str(FIXTURES / f"inventory_sale_{count}.jpg"))
        frame = cv2.resize(image, (round(height * 16 / 9), height), interpolation=cv2.INTER_AREA)
        view = cv_module.read_inventory(frame, cv_module._get_template)
        assert view["page"] == "sale" and view["filtered"]
        assert view["selected"] == selected and view["clear"] != selected


@pytest.mark.parametrize("height", [1080, 864, 720])
def test_return_from_enhancement_menu_to_original_banner(height):
    _load_cn_resources()

    def read(frame):
        return cv_module.read_inventory(frame, cv_module._get_template)

    def frame(name):
        source = cv2.imread(str(FIXTURES / f"inventory_{name}.jpg"))
        return cv2.resize(source, (round(height * 16 / 9), height), interpolation=cv2.INTER_AREA)

    # Entering through the full-inventory prompt can replace Close with Return to Enhancement.
    ce = frame("ce_back")
    view = read(ce)
    assert view["page"] == "ce"
    assert view["close"]["x"] == pytest.approx(162 / 1920, abs=.01)
    assert view["close"]["y"] == pytest.approx(64 / 1080, abs=.01)
    for half in (slice(None, ce.shape[1] // 2), slice(ce.shape[1] // 2, None)):
        partial = ce.copy()
        partial[:, half] = 0
        assert read(partial)["page"] != "ce"

    # The first friendship banner can be a different one with text behind the arrow.
    pool = frame("pool_previous")
    view = read(pool)
    assert view["page"] == "pool"
    assert view["button"] is not None
    assert view["button"]["x"] == pytest.approx(76 / 1920, abs=.01)
    assert view["button"]["y"] == pytest.approx(.5, abs=.01)
    _fill_normalized_rect(pool, (0, .43, .08, .14))
    assert read(pool)["button"] is None


def test_wide_summon_banner_and_independent_confirmation():
    _load_cn_resources()
    frame = cv2.imread(str(FIXTURES / "inventory_fphome.jpg"))
    assert cv_module._find_element_by_name(frame, "FriendPointSummon", "screen_grand_summon")["found"]
    assert not cv_module._find_element_by_name(frame, "FriendPointSummon", CONFIRMATION_ELEMENT)["found"]
    confirmation = cv2.imread(str(FIXTURES / "confirmation_limited.png"))
    wide = np.pad(confirmation, ((0, 0), (240, 240), (0, 0)))
    assert cv_module._find_element_by_name(wide, "FriendPointSummon", CONFIRMATION_ELEMENT)["found"]


@pytest.mark.parametrize("height", [1080, 720])
def test_hundred_summon_uses_button_center_and_excludes_free_ten(height):
    _load_cn_resources()
    for name, expected_x in [("inventory_hundred.jpg", 1557/2400),
                             ("home_limited.png", 1317/1920),
                             ("inventory_fphome.jpg", None),
                             ("confirmation_regular.png", None)]:
        image = cv2.imread(str(FIXTURES / name))
        width = round(image.shape[1] * height / image.shape[0])
        image = cv2.resize(image, (width, height), interpolation=cv2.INTER_AREA)
        match = cv_module._find_element_by_name(
            image, "FriendPointSummon", "button_grand_summon_friends_point_100"
        )
        if expected_x is None:
            assert not match["found"]
        else:
            assert match["found"]
            assert match["x"] == pytest.approx(expected_x, abs=.005)
            assert match["y"] == pytest.approx(.715, abs=.01)


@pytest.mark.parametrize("height", [1080, 720])
def test_servant_filters_and_clipped_selection_controls(height):
    _load_cn_resources()

    def inventory(name):
        frame = cv2.imread(str(FIXTURES / f"inventory_{name}.jpg"))
        size = (round(frame.shape[1] * height / frame.shape[0]), height)
        return cv_module.read_inventory(
            cv2.resize(frame, size, interpolation=cv2.INTER_AREA), cv_module._get_template
        )

    top = inventory("servants")
    assert top["stars"] == [True, True, True, False, False]
    assert top["classes"] == [True] * 7 + [False] * 8
    kind = inventory("servant_kind")
    assert kind["kinds"] == [True, False, False]
    assert kind["kindY"] == pytest.approx(671/1080, abs=.01)
    assert inventory("clipped_sale")["page"] != "sale"
    assert inventory("resized_menu")["page"] == "enhance"
