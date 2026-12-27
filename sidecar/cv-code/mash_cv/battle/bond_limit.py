"""Readers for raising a servant's bond cap with a lantern (CN client)."""

import re
import time
from typing import Callable, NamedTuple, Optional

import cv2
import numpy as np

from mash_cv.battle.bond import _bond_normalize_text
from mash_cv.core.catalog import ServantCatalog
from mash_cv.core.geometry import DIGIT_REFERENCE_HEIGHT, DIGIT_REFERENCE_WIDTH
from mash_cv.core.templates import TemplateStore
from mash_cv.core.text import _fuzzy_score, _ocr_region
from mash_cv.ocr.service import OcrService

# Bond result page: one text column per owned party position, support excluded.
BOND_COLUMN_CENTERS = (0.154, 0.328, 0.502, 0.676, 0.850)
BOND_COLUMN_WIDTH = 0.17
BOND_COLUMN_TEXT_Y, BOND_COLUMN_TEXT_HEIGHT = 0.68, 0.10
# "NEXT 244,356" sits below the line that counts up, and only shows once it ends.
BOND_NEXT_Y, BOND_NEXT_HEIGHT, BOND_NEXT_WIDTH = 0.733, 0.039, 0.15
BOND_NEXT_MIN_RATIO = 0.15
BOND_FRAME_INTERVAL_SECONDS = 0.04
# The count takes about 1.1 seconds. Without a level-up or a NEXT nothing marks
# its end, but then the page also stays until it is tapped.
BOND_COUNT_TIMEOUT_SECONDS = 2.5
# A level-up covers the page with its artwork about half a second after the count.
BOND_SETTLED_WINDOW_SECONDS = 0.3


class ColumnMark(NamedTuple):
    template: str
    # Top left corner in 1920x1080 pixels, x relative to the column center.
    x: int
    y: int
    threshold: float
    # How far above its place the mark is already accepted.
    drop: int = 0


# Only the first two characters of "等级提升": stars cross the other two. The
# mark drops into place while the artwork already slides in from the left.
LEVEL_UP_MARK = ColumnMark("battle-result/text_bond_column_level_up", -104, 532, 0.57, drop=64)
# Stands for the first ten levels once the cap is above 10.
ABOVE_BASE_CAP_MARK = ColumnMark("battle-result/icon_bond_above_base_cap", -126, 646, 0.5)
MARK_SEARCH_PIXELS = 6
# The level-up overlay dims these columns and draws its own bright text on top.
OVERLAID_COLUMNS = (3, 4)
OVERLAY_TEXT_LUMA = 85
MARK_MIN_VISIBLE_PIXELS = 800

# The cap pages have a fixed layout. Recognizing each field as a single line is
# far faster than text detection, which also splits "12 / 13" at its two font
# sizes.
SERVANT_TITLE_REGION = {"x": 0.55, "y": 0.0, "w": 0.44, "h": 0.13}
DETAIL_LEVEL_REGION = {"x": 0.6345, "y": 0.667, "w": 0.104, "h": 0.074}
DETAIL_BUTTON_REGION = {"x": 0.845, "y": 0.862, "w": 0.09, "h": 0.04}
# The bond row and its action button move together, independently of the title.
DETAIL_PANEL_OFFSETS = (0.0, -48 / 1080)
RELEASE_TITLE_REGION = {"x": 0.63, "y": 0.005, "w": 0.362, "h": 0.09}
RELEASE_LEVEL_REGION = {"x": 0.339, "y": 0.333, "w": 0.104, "h": 0.074}
RELEASE_NEXT_LEVEL_REGION = {"x": 0.695, "y": 0.333, "w": 0.104, "h": 0.074}
# Starting further left would take the foot of the lantern for a digit.
RELEASE_REQUIRED_REGION = {"x": 0.386, "y": 0.744, "w": 0.052, "h": 0.042}
RELEASE_OWNED_REGION = {"x": 0.386, "y": 0.778, "w": 0.052, "h": 0.042}
RELEASE_QP_REQUIRED_REGION = {"x": 0.565, "y": 0.882, "w": 0.122, "h": 0.042}
RELEASE_QP_OWNED_REGION = {"x": 0.55, "y": 0.942, "w": 0.137, "h": 0.042}
RELEASE_BUTTON_REGION = {"x": 0.845, "y": 0.89, "w": 0.09, "h": 0.085}
CONFIRM_PROMPT_REGION = {"x": 0.33, "y": 0.68, "w": 0.33, "h": 0.056}
CONFIRM_QP_REGION = {"x": 0.52, "y": 0.425, "w": 0.156, "h": 0.05}
RESULT_PROMPT_REGION = {"x": 0.385, "y": 0.90, "w": 0.23, "h": 0.065}
RESULT_LEVEL_REGION = {"x": 0.527, "y": 0.727, "w": 0.104, "h": 0.074}
CONFIRM_BUTTON_REGION = {"x": 0.605, "y": 0.785, "w": 0.10, "h": 0.065}

MAX_BOND_LEVEL = 15
LINE_MIN_CONFIDENCE = 0.8
SERVANT_NAME_THRESHOLD = 0.72
# Title label -> the catalog classNames it is printed for. 越兽 goes before 兽, which it ends with.
CLASS_LABELS = {
    "剑兵": ("saber",),
    "弓兵": ("archer",),
    "枪兵": ("lancer",),
    "骑兵": ("rider",),
    "魔术师": ("caster",),
    "暗杀者": ("assassin",),
    "狂战士": ("berserker",),
    "盾兵": ("shielder",),
    "裁定者": ("ruler",),
    "复仇者": ("avenger",),
    "他人格": ("alterEgo",),
    "月之癌": ("moonCancer",),
    "降临者": ("foreigner",),
    "身披角色者": ("pretender",),
    "越兽": ("unBeastOlgaMarie",),
    "兽": ("beast", "beastEresh"),
}


def _fragments(ocr_service: OcrService, img: np.ndarray, region: dict) -> list[dict]:
    result = _ocr_region(ocr_service, img, region)
    if result.get("error"):
        raise RuntimeError(result["error"])
    return result["fragments"]


def _joined(fragments: list[dict]) -> str:
    return "".join(str(fragment["text"]) for fragment in fragments)


def _read_lines(ocr_service: OcrService, img: np.ndarray, regions: list[dict]) -> list[str]:
    """Recognize every region as one line of text; unclear lines come back empty."""
    ocr = ocr_service.get_ocr()
    if ocr is None:
        raise RuntimeError("OCR is not available")
    height, width = img.shape[:2]
    lines = []
    for region in regions:
        x0, y0 = round(region["x"] * width), round(region["y"] * height)
        crop = img[y0 : y0 + round(region["h"] * height), x0 : x0 + round(region["w"] * width)]
        results, _elapsed = ocr.text_recognizer([crop])
        text, confidence = results[0][:2] if results else ("", 0.0)
        lines.append(re.sub(r"\s", "", str(text)) if float(confidence) >= LINE_MIN_CONFIDENCE else "")
    return lines


def _button(region: dict) -> dict:
    return {"x": region["x"] + region["w"] / 2, "y": region["y"] + region["h"] / 2}


def _number(text: str) -> Optional[int]:
    digits = re.sub(r"[,，.]", "", text)
    return int(digits) if digits.isascii() and digits.isdigit() else None


def _level(text: str) -> tuple[Optional[int], Optional[int]]:
    # The end of the label may reach into the crop.
    match = re.fullmatch(r"级?(\d{1,2})[/／](\d{1,2})", text)
    if match and 0 <= int(match[1]) <= int(match[2]) <= MAX_BOND_LEVEL:
        return int(match[1]), int(match[2])
    return None, None


def _servant_on_page(catalogs: ServantCatalog, title: str, collection_no: int) -> bool:
    """Whether the detail title belongs to servant ``collection_no``.

    Many variants share a name, so the class label and any longer variant name
    must agree too.
    """
    catalog = catalogs.load_servant_catalog()
    expected = next((s for s in catalog if s.get("collectionNo") == collection_no), None)
    if expected is None or not expected.get("nameCN"):
        return False
    text = _bond_normalize_text(title)
    label = next((label for label in CLASS_LABELS if text.endswith(label)), None)
    if label is not None:
        if expected.get("className") not in CLASS_LABELS[label]:
            return False
        text = text[: -len(label)]
    best_name, best_rank = "", (0.0, 0)
    for servant in catalog:
        name = _bond_normalize_text(str(servant.get("nameCN") or ""))
        if not name or (label is not None and servant.get("className") not in CLASS_LABELS[label]):
            continue
        rank = (_fuzzy_score(text, name), len(name))
        if rank > best_rank:
            best_name, best_rank = name, rank
    return best_rank[0] >= SERVANT_NAME_THRESHOLD and best_name == _bond_normalize_text(expected["nameCN"])


def _mark_score(store: TemplateStore, img: np.ndarray, column: int, mark: ColumnMark, overlay: bool) -> float:
    """Best correlation of ``mark`` near its place in ``column``, ignoring overlay text."""
    template = store.get_template(mark.template).astype(np.float32)
    height, width = template.shape[:2]
    sx, sy = img.shape[1] / DIGIT_REFERENCE_WIDTH, img.shape[0] / DIGIT_REFERENCE_HEIGHT
    x = round(BOND_COLUMN_CENTERS[column] * DIGIT_REFERENCE_WIDTH) + mark.x - MARK_SEARCH_PIXELS
    drop = 0 if overlay else mark.drop
    y = mark.y - MARK_SEARCH_PIXELS - drop
    size = (width + 2 * MARK_SEARCH_PIXELS, height + 2 * MARK_SEARCH_PIXELS + drop)
    crop = img[round(y * sy) : round((y + size[1]) * sy), round(x * sx) : round((x + size[0]) * sx)]
    if crop.shape[1::-1] != size:
        crop = cv2.resize(crop, size, interpolation=cv2.INTER_AREA if sx > 1 else cv2.INTER_CUBIC)
    gray = cv2.cvtColor(crop, cv2.COLOR_BGR2GRAY).astype(np.float32)
    if not overlay or column not in OVERLAID_COLUMNS:
        return float(cv2.matchTemplate(gray, template, cv2.TM_CCOEFF_NORMED).max())
    visible = cv2.dilate((gray > OVERLAY_TEXT_LUMA).astype(np.uint8), np.ones((5, 5), np.uint8)) == 0
    best = 0.0
    for dy in range(gray.shape[0] - height + 1):
        for dx in range(gray.shape[1] - width + 1):
            window = (slice(dy, dy + height), slice(dx, dx + width))
            shown = visible[window]
            if np.count_nonzero(shown) < MARK_MIN_VISIBLE_PIXELS:
                continue
            a, b = gray[window][shown], template[shown]
            a, b = a - a.mean(), b - b.mean()
            norm = float(np.sqrt((a * a).sum() * (b * b).sum()))
            if norm > 1e-3:
                best = max(best, float((a * b).sum()) / norm)
    return best


def _read_bond_columns(
    ocr_service: OcrService, store: TemplateStore, img: np.ndarray, columns: list[int], overlay: bool = False
) -> dict:
    """Read the cap state and level-up marks of the requested bond result columns.

    Neighbouring point totals nearly touch, so every column gets its own crop.
    With ``overlay`` the level-up overlay covers the page.
    """
    results = []
    for column in columns:
        if not 0 <= column < len(BOND_COLUMN_CENTERS):
            results.append({"state": None, "leveledUp": False, "aboveBaseCap": False})
            continue
        region = {
            "x": BOND_COLUMN_CENTERS[column] - BOND_COLUMN_WIDTH / 2,
            "y": BOND_COLUMN_TEXT_Y,
            "w": BOND_COLUMN_WIDTH,
            "h": BOND_COLUMN_TEXT_HEIGHT,
        }
        text = _joined(_fragments(ocr_service, img, region)).upper()
        # A lone "+ 6,590" is still counting up and may yet end at the cap.
        state = "max" if "最大" in text else "gaining" if "NEXT" in text else None
        results.append(
            {
                "state": state,
                "leveledUp": _has_mark(store, img, column, LEVEL_UP_MARK, overlay),
                "aboveBaseCap": _has_mark(store, img, column, ABOVE_BASE_CAP_MARK, overlay),
            }
        )
    return {"columns": results}


def _bond_next_ratios(img: np.ndarray) -> list[float]:
    """Share of golden NEXT pixels in every column."""
    height, width = img.shape[:2]
    rows = slice(round(BOND_NEXT_Y * height), round((BOND_NEXT_Y + BOND_NEXT_HEIGHT) * height))
    ratios = []
    for center in BOND_COLUMN_CENTERS:
        left, right = center - BOND_NEXT_WIDTH / 2, center + BOND_NEXT_WIDTH / 2
        crop = img[rows, round(left * width) : round(right * width)].astype(np.int16)
        blue, green, red = crop[..., 0], crop[..., 1], crop[..., 2]
        ratios.append(float(((red > 170) & (green > 100) & (blue < 110) & (red - blue > 90)).mean()))
    return ratios


def _has_mark(store: TemplateStore, img: np.ndarray, column: int, mark: ColumnMark, overlay: bool = False) -> bool:
    return (
        0 <= column < len(BOND_COLUMN_CENTERS) and _mark_score(store, img, column, mark, overlay) >= mark.threshold
    )


def _bond_totals_settled(store: TemplateStore, img: np.ndarray) -> bool:
    return max(_bond_next_ratios(img)) >= BOND_NEXT_MIN_RATIO or any(
        _has_mark(store, img, column, LEVEL_UP_MARK) for column in range(len(BOND_COLUMN_CENTERS))
    )


def _watch_bond_columns(
    ocr_service: OcrService, store: TemplateStore, grab: Callable[[], np.ndarray], columns: list[int]
) -> dict:
    """Read the requested bond result columns once their totals stop counting up.

    A level-up hides them again sooner than OCR answers, so this collects the
    frames first and reads the best one afterwards.
    """
    leveled_up, above_base_cap = [False] * len(columns), [False] * len(columns)

    def note(marks: list[bool], img: np.ndarray, mark: ColumnMark) -> None:
        for index, column in enumerate(columns):
            marks[index] = marks[index] or _has_mark(store, img, column, mark)

    deadline = time.monotonic() + BOND_COUNT_TIMEOUT_SECONDS
    img = grab()
    while not _bond_totals_settled(store, img) and time.monotonic() < deadline:
        note(above_base_cap, img, ABOVE_BASE_CAP_MARK)
        time.sleep(BOND_FRAME_INTERVAL_SECONDS)
        img = grab()

    best, best_ratio = img, -1.0
    deadline = time.monotonic() + BOND_SETTLED_WINDOW_SECONDS
    while True:
        note(above_base_cap, img, ABOVE_BASE_CAP_MARK)
        note(leveled_up, img, LEVEL_UP_MARK)
        ratio = sum(_bond_next_ratios(img))
        if ratio > best_ratio:
            best, best_ratio = img, ratio
        if time.monotonic() >= deadline:
            break
        time.sleep(BOND_FRAME_INTERVAL_SECONDS)
        img = grab()

    result = _read_bond_columns(ocr_service, store, best, columns)
    for index, column in enumerate(result["columns"]):
        column["leveledUp"] = column["leveledUp"] or leveled_up[index]
        column["aboveBaseCap"] = column["aboveBaseCap"] or above_base_cap[index]
    return result


def _read_bond_limit_page(
    catalogs: ServantCatalog, ocr_service: OcrService, img: np.ndarray, collection_no: int
) -> dict:
    title = _read_lines(ocr_service, img, [RELEASE_TITLE_REGION])[0]
    if "上限开放" in title:
        # The confirmation covers the page below its title.
        prompt = _read_lines(ocr_service, img, [CONFIRM_PROMPT_REGION])[0]
        if "是否进行" in prompt:
            cost, accept = _read_lines(ocr_service, img, [CONFIRM_QP_REGION, CONFIRM_BUTTON_REGION])
            return {
                "page": "confirm",
                "qpRequired": _number(cost),
                "button": _button(CONFIRM_BUTTON_REGION) if accept in ("决定", "決定") else None,
            }
        current, following, required, owned, qp_required, qp_owned, accept = _read_lines(
            ocr_service,
            img,
            [
                RELEASE_LEVEL_REGION,
                RELEASE_NEXT_LEVEL_REGION,
                RELEASE_REQUIRED_REGION,
                RELEASE_OWNED_REGION,
                RELEASE_QP_REQUIRED_REGION,
                RELEASE_QP_OWNED_REGION,
                RELEASE_BUTTON_REGION,
            ],
        )
        level, cap = _level(current)
        return {
            "page": "release",
            "level": level,
            "cap": cap,
            "nextCap": _level(following)[1],
            "required": _number(required),
            "owned": _number(owned),
            "qpRequired": _number(qp_required),
            "qpOwned": _number(qp_owned),
            "button": _button(RELEASE_BUTTON_REGION) if accept in ("开放", "開放") else None,
        }

    def detail_level(offset: float) -> tuple[Optional[int], Optional[int]]:
        region = {**DETAIL_LEVEL_REGION, "y": DETAIL_LEVEL_REGION["y"] + offset}
        return _level(_read_lines(ocr_service, img, [region])[0])

    def detail(name: str, level: Optional[int], cap: Optional[int], button: Optional[dict]) -> dict:
        return {
            "page": "detail",
            "servantName": name,
            "servantMatched": _servant_on_page(catalogs, name, collection_no),
            "level": level,
            "cap": cap,
            "button": button,
        }

    for offset in DETAIL_PANEL_OFFSETS:
        button_region = {**DETAIL_BUTTON_REGION, "y": DETAIL_BUTTON_REGION["y"] + offset}
        button = _read_lines(ocr_service, img, [button_region])[0]
        can_release = "上限开放" in button
        if not can_release and "圣杯转临" not in button and "从者强化" not in button:
            continue
        level, cap = detail_level(offset)
        name = _joined(_fragments(ocr_service, img, SERVANT_TITLE_REGION))
        return detail(name, level, cap, _button(button_region) if can_release else None)

    prompt, raised = _read_lines(ocr_service, img, [RESULT_PROMPT_REGION, RESULT_LEVEL_REGION])
    level, cap = _level(raised)
    if "点击游戏界面" in prompt and cap is not None:
        return {"page": "result", "level": level, "cap": cap, "button": _button(RESULT_PROMPT_REGION)}

    # A fully enhanced servant at level 120 shows no button at all.
    for offset in DETAIL_PANEL_OFFSETS:
        level, cap = detail_level(offset)
        if level is None or level == cap < MAX_BOND_LEVEL:
            # At the cap the release button must be there, so it is still loading.
            continue
        name = _joined(_fragments(ocr_service, img, SERVANT_TITLE_REGION))
        if _bond_normalize_text(name).endswith(tuple(CLASS_LABELS)):
            return detail(name, level, cap, None)
    return {"page": "other"}
