"""
mash-cv: OpenCV-based screen detection sidecar for mash.

Long-running process. Reads JSON commands from stdin (one per line),
writes JSON responses to stdout (one per line). Every request may carry an
``id`` field; if present, the response echoes the same ``id`` so the caller
can ignore stale responses left over from a previously timed-out request.

Protocol
--------
Lifecycle / streaming:
→ {"cmd":"ping"}                                    ← {"ok":true}
→ {"cmd":"load_templates","dir":"..."}              ← {"ok":true,"count":3}
→ {"cmd":"load_config","path":"..."}                ← {"ok":true,"screens":4}
→ {"cmd":"set_server","server":"JP"|"CN"|"TW"}           ← {"ok":true,"server":"CN","ocrReset":true}
→ {"cmd":"set_digit_recognition_mode","mode":"disabled"|"enabled"|"shadow"}
→ {"cmd":"set_sequence_recognition_mode","mode":"disabled"|"enabled"|"shadow"}
                                                    ← {"ok":true,"mode":"shadow"}
→ {"cmd":"start_stream","adbPath":"...","jarPath":"...","serial":"...","displayId":0,"maxSize":1920,"bitRate":12000000,"maxFps":15}
                                                    ← {"ok":true,"width":1080,"height":1920,"displayId":0}
→ {"cmd":"stop_stream"}                             ← {"ok":true,"running":false}
→ {"cmd":"release_ocr"}                             ← {"ok":true,"released":true}
→ {"cmd":"get_frame","quality":85,"waitSeconds":10} ← {"ok":true,"jpegB64":"...","width":w,"height":h}
→ {"cmd":"quit"}                                    (process exits)

CV (every CV command also accepts ``imagePath``; if omitted the latest scrcpy
stream frame is used):

→ {"cmd":"detect"}                                  ← {"screen":"TeamConfirm","score":0.91}
→ {"cmd":"find_element","templateKey":"attack_button",
    "region":{"x":0.0,"y":0.75,"w":1.0,"h":0.25},"threshold":0.8}
                                                    ← {"found":true,"x":0.45,"y":0.32,"score":0.87,"region":{...}}
→ {"cmd":"find_element_by_name","screen":"Battle","element":"attackButton"}
                                                    ← {"found":true,"x":0.82,"y":0.88,"score":0.89,"region":{...}}
→ {"cmd":"probe_order_change_selection","slotX":0.264,"slotY":0.25556,"server":"JP"}
                                                    ← {"ok":true,"selected":true,"brightCount":1,
                                                       "sampleLumas":[...]}
→ {"cmd":"read_battle_scene","region":{...},"debug":false}
                                                    ← {"scene":1,"total":3}  (both null if anchor misses;
                                                       when "debug":true the response also carries a
                                                       "diagnostics" object with anchorScore, stripRegion,
                                                       per-digit candidates+kept lists, splitAt, bestGap,
                                                       avgWidth, and a failReason enum.)
→ {"cmd":"find_noble_phantasms"}                    ← {"slots":[{"slot":0,"cardRegion":{...},
                                                                  "ready":true,"readySource":"glow",
                                                                  "npGlowScore":0.61}, ...]}
→ {"cmd":"find_supports","expectedName":"アルトリア・キャスター",
    "expectedNames":["アルトリア・キャスター","キャストリア"],
    "expectedNpNames":["きみをいだく希望の星"]}
                                                    ← {"supports":[{"rowRegion":{...},"tap":{...},
                                                                    "nameText":"...","npText":"...",
                                                                    "nameScore":..,"npScore":..,...}],
                                                       "diagnostics":{"listRegion":{...},
                                                                      "nameCandidates":[...],
                                                                      "npCandidates":[...],
                                                                      "fragments":[...],
                                                                      "fragmentCount":N,
                                                                      "nameOnlyFallback":bool,
                                                                      "nameOnlyReason":"..."}}
→ {"cmd":"ocr_region","region":{...}}
                                                    ← {"fragments":[{"text":"...","region":{...},
                                                                      "ocrConfidence":0.98}, ...],
                                                       "fullText":"..."}
→ {"cmd":"read_bond_level_up","debug":false}        ← {"ok":true,"bondLevelAfter":6,
                                                       "servantNameMatched":"歌果",...}
→ {"cmd":"read_level_digits","region":{...},"debug":false}
                                                    ← {"found":true,"current":90,"max":90,
                                                       "text":"90/90"}
→ {"cmd":"read_craft_essence_grid","region":{...}}
                                                    ← {"found":true,"cells":[{"row":0,"col":0,
                                                       "level":32,"levelCap":50,"rarity":1,
                                                       "limitBreaks":4,"locked":true,
                                                       "lockScore":0.99,"artFingerprint":"..."}]}
→ {"cmd":"verify_support_ce","region":{...},
    "templatePath":"/.../assets/ces/{id}/card_ce.png","threshold":0.7}
                                                    ← {"score":0.81,"passed":true}
"""

import hashlib
import json
import os
import re
import sys
import time
import unicodedata
from contextlib import contextmanager
from functools import partial
from typing import Any, Optional

import cv2
import numpy as np

from mash_cv.battle.bond import _read_bond_level_up
from mash_cv.battle.cards import DEFAULT_COMMAND_CARD_SLOTS, _find_command_cards
from mash_cv.battle.noble_phantasms import DEFAULT_NP_CARD_SLOTS, _find_noble_phantasms
from mash_cv.battle.presentation import _load_command_card_frame
from mash_cv.battle.probes import (
    ORDER_CHANGE_SELECTION_POINT_Y,
    _probe_order_change_selection,
    _probe_skill_use_dialog,
)
from mash_cv.battle.scene import _read_battle_scene
from mash_cv.core.digits import _digit_template_key
from mash_cv.core.frames import FrameSource
from mash_cv.core.geometry import DEFAULT_REGION, _clamp_norm_rect, _crop_template
from mash_cv.core.matching import _match_template_region_multiscale, _resize_template
from mash_cv.core.ocr import OcrService
from mash_cv.core.resampling import _needs_low_resolution_compensation
from mash_cv.core.sampling import _read_region_luma
from mash_cv.core.session import CvSession
from mash_cv.core.templates import TemplateLoadError, TemplateStore, _read_template_image
from mash_cv.core.text import _fuzzy_score, _normalize_jp_text, _ocr_region, _poly_to_norm_rect
from mash_cv.detection.elements import _find_element, _find_element_by_name
from mash_cv.detection.screen import _detect_screen
from mash_cv.enhancement.craft_essence import (
    _read_craft_essence_grid,
    _read_craft_essence_main_target,
)
from mash_cv.enhancement.grid import _find_item_grid
from mash_cv.enhancement.levels import (
    LEVEL_DIGIT_BRIGHT_THRESHOLD,
    LEVEL_DIGIT_MIN_SCORE,
    LEVEL_DIGIT_TEMPLATE_PREFIX,
    LEVEL_DIGIT_TEMPLATE_SUFFIX,
    _read_level_digits,
)
from mash_cv.enhancement.servant import _find_enhancement_servant_grid
from mash_cv.host.io import configure_stdio
from mash_cv.quests.rows import _find_interlude_rows, _find_rank_up_quest_rows


SUPPORT_LIST_REGION = {"x": 0.177, "y": 0.233, "w": 0.466, "h": 0.76}


# Two text fragments belong to the same support row iff their y-centers are
# within this fraction of the image height. In the reference screenshot the
# servant-name line sits ~0.05 of image height above the NP-name line; rows
# are spaced ~0.28 apart. 0.10 leaves comfortable margin both ways.
SUPPORT_ROW_PAIR_DY = 0.10


# NP text sits on the lower line of a support row. This keeps servants whose
# display name equals their NP name from pairing the same OCR fragment with
# itself as both "name" and "NP".
SUPPORT_NP_BELOW_NAME_MIN_DY = 0.005


# Fuzzy-match thresholds for OCR'd Japanese. Game OCR is lossy (the model
# occasionally substitutes look-alike kana / drops trailing characters), so
# 0.65 lets through the typical 1-2 character error per name without
# admitting unrelated fragments.
SUPPORT_NAME_THRESHOLD = 0.65
SUPPORT_NP_THRESHOLD = 0.65


# The blue name/NP panel moves within the row when a friend message is shown.
# Search near the button-relative position, then measure the text strips from
# the panel itself. Values are normalized to the full frame.
SUPPORT_TEXT_PANEL_SEARCH_TOP_DY = 0.072
SUPPORT_TEXT_PANEL_SEARCH_BOTTOM_DY = 0.130
SUPPORT_TEXT_PANEL_PROBE_X = (0.580, 0.630)


SUPPORT_TEXT_PANEL_MIN_BLUE_HEIGHT = 0.012
SUPPORT_TEXT_PANEL_DEFAULT_TOP_DY = 0.081
SUPPORT_TEXT_X = 0.272
SUPPORT_GRAND_TEXT_X = 0.300
SUPPORT_ROW_NAME_REGION_RIGHT = 0.615
SUPPORT_ROW_NAME_REGION_DY = 0.009
SUPPORT_ROW_NAME_REGION_H = 0.048


# The NP strip includes the trailing Lv. / 等级 before the skill panel.
SUPPORT_ROW_NP_REGION_RIGHT = 0.640
SUPPORT_ROW_NP_REGION_DY = 0.057
SUPPORT_ROW_NP_REGION_H = 0.050


# The servant's current level is rendered above the portrait, to the left of
# the name/NP strips. The y-position is derived from the matched name row so
# it remains valid after scrolling.
SUPPORT_ROW_LEVEL_REGION_X = 0.030
SUPPORT_ROW_LEVEL_REGION_Y_OFFSET = -0.140
SUPPORT_ROW_LEVEL_REGION_W = 0.140
SUPPORT_ROW_LEVEL_REGION_H = 0.125
SUPPORT_SERVANT_LEVEL_MAX = 120
SUPPORT_SKILL_LEVEL_MIN_SCORE = 0.34
SUPPORT_SKILL_LEVEL_TEN_MIN_SCORE = 0.56
SUPPORT_SKILL_LEVEL_DEDICATED_MIN_SCORE = 0.62
SUPPORT_SKILL_LEVEL_DEDICATED_MIN_MARGIN = 0.06
SUPPORT_SKILL_LEVEL_ZERO_MIN_SCORE = 0.70
SUPPORT_SKILL_LEVEL_GENERIC_MIN_MARGIN = 0.12
SUPPORT_SKILL_LEVEL_ZERO_ROI = {"x": 0.323, "y": 0.431, "w": 0.431, "h": 0.569}


SUPPORT_SKILL_LEVEL_ZERO_WIDE_ROI = {"x": 0.25, "y": 0.431, "w": 0.55, "h": 0.569}


SUPPORT_SKILL_LEVEL_DIGIT_ROI = {"x": 0.015, "y": 0.462, "w": 0.446, "h": 0.538}


SUPPORT_NAME_ONLY_ROW_H = 0.083


# Score-badge anchor — replaces the old contour-based skill-icon detector.
# The "分值 +N" badge always lives in this narrow vertical strip on the
# right side of every visible support row; the strip excludes the colored
# rarity cards / handshake icon to its left and right.
SUPPORT_SCORE_STRIP_REGION = {"x": 0.796, "y": 0.232, "w": 0.060, "h": 0.768}


# The badge is rendered as a compact saturated mid-blue rounded square
# with stacked "分值" / "+N" text. Pure grayscale Canny on the strip
# can't distinguish it from the also-rounded "X分钟前" /
# "友情点 +25" labels nearby (their outlines have similar aspects), so
# we first threshold the strip in HSV to keep only the badge's blue
# pixels, then run findContours on the binary mask. The threshold is
# wide enough to cover both the dark-blue active state and the slightly
# washed-out variant seen at smaller event-CE values like "+0" / "+2".
SUPPORT_SCORE_HSV_LOW = (95, 80, 110)


SUPPORT_SCORE_HSV_HIGH = (130, 255, 255)


SUPPORT_SCORE_ANCHOR_X = 0.799


# Include the complete right-most digit. The previous 0.0355 crop clipped
# the right edge of Grand score ``6`` on 2560x1440 support rows, which made
# RapidOCR alternate between ``0`` and ``2`` for otherwise identical text.
SUPPORT_SCORE_ANCHOR_W = 0.038
SUPPORT_SCORE_ANCHOR_H = 0.063


# The numeric score line occupies the lower half of the compact badge.
# Feeding this tight line directly to RapidOCR's recognizer is materially
# more stable than asking the detector to rediscover the tiny text box,
# especially for JP Grand scores such as ``+14/+16``.
SUPPORT_SCORE_VALUE_Y0 = 0.50


SUPPORT_SCORE_VALUE_Y1 = 0.94


# Grand values are re-read as two overlapping segments after the full-line
# OCR establishes that the badge contains two scores. This keeps the slash
# out of each numeric token: at small values such as ``+5/+8`` the JP model
# can otherwise turn the narrow slash into an extra ``1`` (``-51+8``).
SUPPORT_SCORE_GRAND_LEFT_X1 = 0.50


SUPPORT_SCORE_GRAND_RIGHT_X0 = 0.35
SUPPORT_STAR_MAP_SCORE_MAX = 62
SUPPORT_GRAND_STAR_MAP_SCORE_MAX = 16
SUPPORT_SCORE_BBOX_MIN_W = 0.025
SUPPORT_SCORE_BBOX_MAX_W = 0.045
SUPPORT_SCORE_BBOX_MIN_H = 0.045
SUPPORT_SCORE_BBOX_MAX_H = 0.080
SUPPORT_SCORE_BBOX_MIN_ASPECT = 0.45
SUPPORT_SCORE_BBOX_MAX_ASPECT = 1.40
SUPPORT_SCORE_SCAN_X = 0.799
SUPPORT_SCORE_SCAN_W = 0.0355
SUPPORT_SCORE_SCAN_MIN_BLUE_FRACTION = 0.22
SUPPORT_SCORE_SCAN_MIN_RUN_ROWS = 4
SUPPORT_ROW_ANCHOR_REGION = {"x": 0.846, "y": 0.242, "w": 0.079, "h": 0.758}


SUPPORT_ROW_ANCHOR_X = 0.846
SUPPORT_ROW_ANCHOR_W = 0.079
SUPPORT_ROW_ANCHOR_MIN_W = 0.055
SUPPORT_ROW_ANCHOR_MIN_H = 0.080
SUPPORT_ROW_ANCHOR_MIN_AREA = 3500.0
SUPPORT_CONFIRM_BUTTON_MIN_W = 0.055
SUPPORT_CONFIRM_BUTTON_MAX_W = 0.085
SUPPORT_CONFIRM_BUTTON_MIN_H = 0.038
SUPPORT_CONFIRM_BUTTON_MAX_H = 0.082
SUPPORT_CONFIRM_BUTTON_MIN_ASPECT = 1.5
SUPPORT_CONFIRM_BUTTON_MAX_ASPECT = 3.5
SUPPORT_CONFIRM_BUTTON_MIN_AREA = 1800.0
SUPPORT_CONFIRM_BUTTON_TEMPLATE = "screen_support/button_support_form_confirm"


SUPPORT_CONFIRM_BUTTON_TEMPLATE_THRESHOLD = 0.70
SUPPORT_CONFIRM_BUTTON_TO_ROW_TOP_DY = 0.116
SUPPORT_CONFIRM_BUTTON_ROW_MATCH_TOLERANCE = 0.035
SUPPORT_PANEL_ANCHOR_TO_SCORE_TOP_DY = 0.1667
SUPPORT_BUTTON_ANCHOR_TO_SCORE_TOP_DY = 0.147


# The red craft-essence icon above the three Grand CE slots is a
# fixed UI element, unlike the avatar ribbon's text and bright flourish.
# Dimensions/offsets come from the 2560×1440 fixture. Search only the
# icon's projected position in each confirmed support row.
SUPPORT_GRAND_BADGE_TEMPLATE = "shared/icon_grand_craft_essence"


SUPPORT_GRAND_BADGE_DX = -0.678125
SUPPORT_GRAND_BADGE_DY = -0.01597222222222222
SUPPORT_GRAND_BADGE_W = 43 / 2560
SUPPORT_GRAND_BADGE_H = 50 / 1440
SUPPORT_GRAND_BADGE_ROI_PAD_X = 0.006
SUPPORT_GRAND_BADGE_ROI_PAD_Y = 0.008


# Real Grand rows score 0.939–1.000 at 2560/1920/1280 widths;
# ordinary rows in the negative fixtures peak at 0.264.
SUPPORT_GRAND_BADGE_MATCH_THRESHOLD = 0.80


# Per-row NMS y-distance — rows are pitched ~0.28 apart in the list,
# so 0.05 collapses any duplicate masks (which only ever occur from
# morphology-induced contour splits at the same row).
SUPPORT_SCORE_NMS_DY = 0.05


# Vertical search window for matching a badge anchor to an OCR-detected
# row. The OCR row centres on the servant-name / NP-name text band at
# the *top* of the support card, while the badge lives in the lower
# half (alongside the skill icons), so the anchor centre y typically
# sits ~0.13 below the OCR row centre. We accept any anchor whose
# centre y lies in [row.y - 0.03, row.y + row.h + 0.18] — that fully
# spans the card while leaving > 0.05 of clearance to the next row
# (rows are pitched ~0.28 apart).
SUPPORT_SCORE_ROW_MATCH_ABOVE_DY = 0.03
SUPPORT_SCORE_ROW_MATCH_BELOW_DY = 0.18


# x/y-offsets from the badge centre to each skill-icon centre, for the
# two panel layouts. Empirically derived by running Canny + bbox
# detection on the visible skill icons of every checked-in support
# fixture (debug_2-10-1, debug_3, error_*, debug_1_skill_5_10_4,
# debug_2_append_5_skill) and averaging the (icon_cx - anchor_cx,
# icon_cy - anchor_cy) deltas. Owned skills are pitched ~0.0355 apart
# (matching the 3-icon row), append skills are pitched ~0.0295 apart
# (matching the denser 5-icon row).
SUPPORT_SCORE_TO_SKILL_OFFSETS_OWNED = [-0.155, -0.120, -0.084]


SUPPORT_SCORE_TO_SKILL_OFFSETS_APPEND = [-0.155, -0.125, -0.096, -0.067, -0.037]


SUPPORT_SCORE_TO_SKILL_DY = 0.008
SUPPORT_SCORE_SLOT_W = 0.029
SUPPORT_SCORE_SLOT_H = 0.056


# Anchor-driven panel detection — discriminates owned (3 icons) from
# append (5 icons) by sampling the slot position that ONLY exists in
# the append layout (-0.037 from the badge centre, the rightmost append
# icon, sitting just left of the badge). On an append row this slot
# holds a saturated coloured icon; on an owned row it falls on the
# desaturated panel background between the rightmost owned icon and
# the badge. Empirically the mean HSV saturation in this slot stays
# below ~70 for every checked-in owned fixture and above ~110 for
# every checked-in append fixture, so a 90 threshold separates them
# robustly without hitting locked-icon edge cases (locked icons keep
# their saturated frame even when the inner art is greyed out).
SUPPORT_SCORE_PANEL_PROBE_DX = -0.037
SUPPORT_SCORE_PANEL_PROBE_DY = 0.008
SUPPORT_SCORE_PANEL_PROBE_W = 0.024
SUPPORT_SCORE_PANEL_PROBE_H = 0.044
SUPPORT_SCORE_PANEL_APPEND_MIN_SAT = 90.0
SUPPORT_SCORE_PANEL_OWNED_MAX_SAT = 70.0


def _cv_code_fingerprint() -> str:
    try:
        with open(__file__, "rb") as fh:
            return hashlib.sha256(fh.read()).hexdigest()[:12]
    except OSError:
        return "unknown"


def _support_diagnostics_meta() -> dict:
    return {
        "cvFile": __file__,
        "cvFingerprint": _cv_code_fingerprint(),
        "supportSkillContourSplit": True,
        "supportRowAnchorSearchRegion": dict(SUPPORT_ROW_ANCHOR_REGION),
    }


def _expected_names_or_single(expected_name: str, expected_names: Optional[list[str]]) -> list[str]:
    names: list[str] = []
    fallback = str(expected_name).strip()
    if fallback:
        names.append(fallback)
    for name in expected_names or []:
        text = str(name).strip()
        if text and text not in names:
            names.append(text)
    return names


def _best_fuzzy_name(text: str, expected_names: list[str]) -> tuple[float, str]:
    best_score = 0.0
    best_name = ""
    candidate = _normalize_support_name_text(text)
    for name in expected_names:
        score = _fuzzy_score(candidate, name)
        if score > best_score:
            best_score = float(score)
            best_name = name
    return best_score, best_name


def _normalize_support_name_text(text: str) -> str:
    """Remove stable UI labels before matching a servant display name."""
    normalized = _normalize_jp_text(text)
    for prefix in ("从者", "サーヴァント"):
        if normalized.startswith(prefix):
            return normalized[len(prefix) :]
    return normalized


def _name_matches_excluded_variant(
    text: str,
    matched_name: str,
    positive_score: float,
    excluded_names: list[str],
) -> tuple[bool, float, str]:
    """Reject text that identifies a sibling variant more strongly.

    Some servants share one collection id while their variants have
    different display names and skills. The ordinary sliding-window score
    intentionally accepts extra OCR text, but that also lets a short name
    such as ``Ｕ－オルガマリー`` match inside the longer sibling name
    ``オルガマリー・アニムスフィア``. Negative candidates preserve the
    tolerant OCR behavior while requiring evidence unique to the selected
    variant whenever the OCR fragment is common to both names.
    """
    if not excluded_names:
        return False, 0.0, ""

    excluded_score, excluded_name = _best_fuzzy_name(text, excluded_names)
    if excluded_score > positive_score + 1e-6:
        return True, excluded_score, excluded_name

    normalized_text = _normalize_support_name_text(text)
    normalized_match = _normalize_support_name_text(matched_name)
    if normalized_text and normalized_text in normalized_match:
        for name in excluded_names:
            normalized_excluded = _normalize_support_name_text(name)
            if (
                normalized_excluded != normalized_match
                and normalized_text in normalized_excluded
            ):
                return True, excluded_score, name

    return False, excluded_score, excluded_name


def _support_np_can_pair_with_name(name_cand: dict, np_cand: dict) -> bool:
    """Return whether an NP OCR fragment can belong to a name fragment's row."""
    nr = name_cand["region"]
    npr = np_cand["region"]
    same_box = (
        abs(nr["x"] - npr["x"]) < 1e-6
        and abs(nr["y"] - npr["y"]) < 1e-6
        and abs(nr["w"] - npr["w"]) < 1e-6
        and abs(nr["h"] - npr["h"]) < 1e-6
    )
    if same_box:
        return False
    return np_cand["yc"] > name_cand["yc"] + SUPPORT_NP_BELOW_NAME_MIN_DY


def _support_trim_text_right(crop: np.ndarray) -> np.ndarray:
    """Trim unused panel background after a support-row text value.

    The recognition-only model stretches every input to its fixed tensor
    width. A full-width support panel therefore turns a large blank blue tail
    into repeated dashes or kana. Dark glyph outlines give us a stable right
    edge on both CN and JP, while a generous height-relative pad preserves the
    final glyph and keeps long names at the original maximum boundary.

    If there is not enough ink evidence (for example during a transition),
    keep the original crop so the caller can still fall back normally.
    """
    if crop.size == 0 or crop.ndim < 2:
        return crop

    height, width = crop.shape[:2]
    if height <= 0 or width <= 0:
        return crop

    if crop.ndim == 2:
        gray = crop
    else:
        gray = cv2.cvtColor(crop, cv2.COLOR_BGR2GRAY)

    min_dark_pixels = max(3, int(round(height * 0.045)))
    ink_columns = (gray < 90).sum(axis=0) >= min_dark_pixels
    dense_ink = np.convolve(
        ink_columns.astype(np.uint8),
        np.ones(5, dtype=np.uint8),
        mode="same",
    ) >= 2
    active_columns = np.flatnonzero(dense_ink)
    if active_columns.size < 8:
        return crop

    right_padding = max(32, int(round(height * 0.75)))
    trimmed_width = min(width, int(active_columns[-1]) + 1 + right_padding)
    if trimmed_width >= width:
        return crop
    return crop[:, :trimmed_width]


def _support_text_panel_position(
    img: np.ndarray, anchor_y: float
) -> tuple[float, float] | None:
    """Find the top of the blue panel and choose the left edge for its strips."""
    h, w = img.shape[:2]
    if img.ndim != 3:
        return None

    y0 = max(0, round((anchor_y + SUPPORT_TEXT_PANEL_SEARCH_TOP_DY) * h))
    min_height = max(1, round(SUPPORT_TEXT_PANEL_MIN_BLUE_HEIGHT * h))
    y1 = min(h, round((anchor_y + SUPPORT_TEXT_PANEL_SEARCH_BOTTOM_DY) * h) + min_height)
    x0, x1 = (round(fraction * w) for fraction in SUPPORT_TEXT_PANEL_PROBE_X)
    probe = img[y0:y1, x0:x1]
    if probe.shape[0] < min_height or probe.shape[1] == 0:
        return None

    # The right side of the panel has room outside most names and lies to
    # the left of the skill icons. Require a continuous band of blue rows.
    blue = probe[:, :, 0].astype(np.int16) - probe[:, :, 2] >= 30
    blue_rows = np.mean(blue, axis=1) >= 0.8
    runs = np.convolve(
        blue_rows.astype(np.int16), np.ones(min_height, dtype=np.int16), mode="valid"
    )
    panel_starts = np.flatnonzero(runs == min_height)
    if not panel_starts.size:
        return None

    top = y0 + int(panel_starts[0])
    # On a Grand row this strip crosses the panel's left bevel, next to the
    # CE thumbnails. Ordinary rows have solid blue here and start text earlier.
    edge_x = round(SUPPORT_GRAND_TEXT_X * w)
    edge_w = max(1, round(0.004 * w))
    bevel = img[top + min_height // 3 : top + min_height, edge_x : edge_x + edge_w]
    solid_blue = bevel.size > 0 and (
        np.median(bevel[:, :, 0].astype(np.int16) - bevel[:, :, 2]) >= 60
    )
    return top / h, SUPPORT_TEXT_X if solid_blue else SUPPORT_GRAND_TEXT_X


def _support_row_text_regions(panel_top: float, text_x: float) -> tuple[dict, dict]:
    return (
        {
            "x": text_x,
            "y": panel_top + SUPPORT_ROW_NAME_REGION_DY,
            "w": SUPPORT_ROW_NAME_REGION_RIGHT - text_x,
            "h": SUPPORT_ROW_NAME_REGION_H,
        },
        {
            "x": text_x,
            "y": panel_top + SUPPORT_ROW_NP_REGION_DY,
            "w": SUPPORT_ROW_NP_REGION_RIGHT - text_x,
            "h": SUPPORT_ROW_NP_REGION_H,
        },
    )


def _support_recognize_anchor_rows(
    img: np.ndarray,
    ocr: Any,
    confirm_anchors: list[dict],
    text_panels: list[tuple[float, float] | None],
    *,
    crop_origin: tuple[int, int],
    list_bottom: int,
) -> list[tuple[list[list[float]], str, float]]:
    """Recognize support name/NP strips projected from row-button anchors.

    Returned boxes use the same crop-local coordinate system as RapidOCR's
    whole-list detector, so the existing candidate scoring and row-pairing
    pipeline can consume either source without branching.

    ``[]`` means the optimized path could not produce text. Callers should
    fall back to whole-list detection for layouts whose anchors or recognizer
    contract differ from the bundled CN/JP clients.
    """
    recognizer = getattr(ocr, "text_recognizer", None)
    if not confirm_anchors or not callable(recognizer):
        return []

    h, w = img.shape[:2]
    if h <= 0 or w <= 0:
        return []

    jobs: list[tuple[np.ndarray, tuple[int, int, int, int]]] = []
    for anchor, panel in zip(confirm_anchors, text_panels, strict=True):
        anchor_y = float(anchor.get("y", 0.0))
        if panel is None:
            earliest_np_bottom = (
                anchor_y + SUPPORT_TEXT_PANEL_SEARCH_TOP_DY
                + SUPPORT_ROW_NP_REGION_DY + SUPPORT_ROW_NP_REGION_H
            )
            if round(earliest_np_bottom * h) > list_bottom:
                # Even the highest plausible panel would be cut off here.
                continue
            return []
        name_region, np_region = _support_row_text_regions(*panel)
        if round((name_region["y"] + name_region["h"]) * h) > list_bottom:
            continue
        regions = (
            (
                {
                    "x": SUPPORT_ROW_LEVEL_REGION_X,
                    "y": anchor_y + SUPPORT_ROW_LEVEL_REGION_Y_OFFSET,
                    "w": SUPPORT_ROW_LEVEL_REGION_W,
                    "h": SUPPORT_ROW_LEVEL_REGION_H,
                },
                False,
            ),
            (name_region, True),
            (np_region, True),
        )
        for region, trim_text_right in regions:
            x0 = max(0, min(w, int(round(float(region["x"]) * w))))
            y0 = max(0, min(h, int(round(float(region["y"]) * h))))
            x1 = max(
                x0,
                min(
                    w,
                    int(round((float(region["x"]) + float(region["w"])) * w)),
                ),
            )
            y1 = round((float(region["y"]) + float(region["h"])) * h)
            if x1 <= x0 or y1 <= y0 or y1 > list_bottom:
                continue
            text_crop = img[y0:y1, x0:x1]
            if text_crop.size == 0:
                continue
            if trim_text_right:
                text_crop = _support_trim_text_right(text_crop)
                x1 = x0 + text_crop.shape[1]
            jobs.append((text_crop, (x0, y0, x1, y1)))

    if not jobs:
        return []

    try:
        results, _elapsed = recognizer([job[0] for job in jobs])
    except Exception:  # noqa: BLE001 - fall back to whole-list OCR below
        return []
    if not results:
        return []

    crop_x, crop_y = crop_origin
    raw: list[tuple[list[list[float]], str, float]] = []
    for (_text_crop, (x0, y0, x1, y1)), result in zip(jobs, results):
        if not result:
            continue
        text, confidence = result
        text_str = str(text).strip()
        if not text_str:
            continue
        box = [
            [float(x0 - crop_x), float(y0 - crop_y)],
            [float(x1 - crop_x), float(y0 - crop_y)],
            [float(x1 - crop_x), float(y1 - crop_y)],
            [float(x0 - crop_x), float(y1 - crop_y)],
        ]
        raw.append(
            (
                box,
                text_str,
                float(confidence) if confidence is not None else 0.0,
            )
        )
    return raw


def _support_full_list_ocr(ocr: Any, crop: np.ndarray):
    """Run the heavy detector inside the current support-search worker."""
    return ocr(crop)


def _find_supports(
    ocr_service: OcrService, store: TemplateStore,
    img: np.ndarray,
    list_region: dict,
    expected_name: str,
    expected_np_names: list[str],
    name_threshold: float,
    np_threshold: float,
    pair_dy: float,
    include_support_details: bool = False,
    expected_names: Optional[list[str]] = None,
    excluded_names: Optional[list[str]] = None,
    require_np_match: bool = False,
    support_full_list_ocr_fallback: bool = False,
    _force_full_list_ocr: bool = False,
    match_any_servant: bool = False,
) -> dict:
    """OCR the support-select list region and return matched support rows.

    A row is considered a match iff a name fragment that fuzzy-matches
    one of ``expected_names`` and an NP fragment that fuzzy-matches one of
    ``expected_np_names`` are detected with their y-centers within
    ``pair_dy`` of each other. Synthesized row bbox = union of the pair,
    expanded horizontally to the full ``list_region`` width so the
    downstream tap point lands on the row's tap target.

    Always returns rich diagnostics (every name/NP candidate that crossed
    its threshold, plus the raw fragment count) so the debug UI can show
    misses as well as hits.
    """
    expected_name_candidates = _expected_names_or_single(expected_name, expected_names)
    normalized_expected_names = {
        _normalize_jp_text(name) for name in expected_name_candidates if name
    }
    excluded_name_candidates = [
        str(name).strip()
        for name in excluded_names or []
        if str(name).strip()
        and _normalize_jp_text(str(name)) not in normalized_expected_names
    ]
    h, w = img.shape[:2]
    diag: dict = {
        "listRegion": dict(list_region),
        "nameCandidates": [],
        "npCandidates": [],
        "fragmentCount": 0,
        # Every OCR fragment with its fuzzy score against the expected
        # name + its best score across the expected NP list. Surfaced
        # so the debug UI can show *why* a match failed (typically the
        # closest fragment scored 0.4-0.5, just under threshold) without
        # round-tripping back to lower the threshold and re-run.
        "fragments": [],
        # True when we synthesized rows from name candidates alone —
        # either because ``expected_np_names`` was empty (CN servants
        # whose NPs didn't survive translation) or because no OCR
        # fragment cleared ``np_threshold``. Surfacing the reason lets
        # the runner / debug UI flag rows that skipped the NP
        # cross-check so the operator can spot bad data.
        "nameOnlyFallback": False,
        "nameOnlyReason": "",
        "requireNpMatch": bool(require_np_match),
        # Every "助战编队确认" button currently visible on the page,
        # top-to-bottom. Surfaced so the runner can size its scroll
        # swipe so the lowest visible button ends up near the top of
        # the next view (avoids the fixed-distance swipe overshooting
        # and pushing the bottom-row button off-screen on layouts
        # where rows are pitched tighter than the default delta).
        "confirmButtonAnchors": [],
        # Whether at least one Grand servant ("冠位从者") row is
        # currently visible — derived by probing the fixed-offset
        # craft-essence icon next to each detected confirm-button anchor.
        # ``None`` when the active server bundle doesn't ship the
        # icon template (callers fall back to scroll-bar-end).
        "isGrandSectionVisible": None,
        # Per-anchor craft-essence icon match scores aligned 1-1 with
        # ``confirmButtonAnchors``. Each entry is the
        # TM_CCOEFF_NORMED max within that anchor's badge ROI, or
        # ``None`` when the ROI clipped past the frame edge / the
        # template is unavailable. Compare against
        # ``SUPPORT_GRAND_BADGE_MATCH_THRESHOLD`` (currently 0.80) to
        # classify each row independently — the aggregate
        # ``isGrandSectionVisible`` is just ``any(score >= threshold)``
        # and loses the per-row breakdown the debug overlay needs.
        "grandIconAnchorScores": [],
        **_support_diagnostics_meta(),
    }
    if h == 0 or w == 0:
        return {"supports": [], "diagnostics": diag}

    # Detect confirm-button anchors up front so they're always reported
    # in diagnostics (even on the "no name match" paths the runner uses
    # to decide whether and how far to scroll).
    confirm_anchors = _support_find_confirm_button_anchors(store, img)
    diag["confirmButtonAnchors"] = [
        {
            "x": float(a["x"]),
            "y": float(a["y"]),
            "w": float(a["w"]),
            "h": float(a["h"]),
        }
        for a in confirm_anchors
    ]
    grand_scores = _support_grand_badge_scores_per_anchor(store, img, confirm_anchors)
    diag["isGrandSectionVisible"] = _support_grand_section_visible_from_scores(
        grand_scores
    )
    diag["grandIconAnchorScores"] = grand_scores or []

    rx = max(0, int(round(list_region["x"] * w)))
    ry = max(0, int(round(list_region["y"] * h)))
    rw = max(1, min(int(round(list_region["w"] * w)), w - rx))
    rh = max(1, min(int(round(list_region["h"] * h)), h - ry))
    crop = img[ry : ry + rh, rx : rx + rw]
    if crop.size == 0:
        return {"supports": [], "diagnostics": diag}

    ocr = ocr_service.get_ocr()
    if ocr is None:
        return {
            "supports": [],
            "diagnostics": diag,
            "error": "RapidOCR not available",
        }

    used_anchor_row_ocr = False
    if _force_full_list_ocr:
        # Shape/template anchor detection can be unavailable on old resource
        # bundles or unusual layouts. Preserve the proven whole-list detector
        # as a correctness fallback instead of turning those pages into an
        # unconditional miss.
        text_panels = [None] * len(confirm_anchors)
        raw, _ = _support_full_list_ocr(ocr, crop)
    else:
        text_panels = [
            _support_text_panel_position(img, float(anchor["y"]))
            for anchor in confirm_anchors
        ]
        raw = _support_recognize_anchor_rows(
            img,
            ocr,
            confirm_anchors,
            text_panels,
            crop_origin=(rx, ry),
            list_bottom=ry + rh,
        )
        used_anchor_row_ocr = bool(raw)
        if not raw:
            # Shape/template anchor detection can be unavailable on old resource
            # bundles or unusual layouts. Preserve the proven whole-list detector
            # as a correctness fallback instead of turning those pages into an
            # unconditional miss.
            raw, _ = _support_full_list_ocr(ocr, crop)
    if not raw:
        return {"supports": [], "diagnostics": diag}

    def fallback_to_full_list(result: dict) -> dict:
        """Optionally retry a fast anchor-row miss with full-list OCR."""
        if (
            support_full_list_ocr_fallback
            and used_anchor_row_ocr
            and not result["supports"]
        ):
            return _find_supports(ocr_service, store,
                img,
                list_region,
                expected_name,
                expected_np_names,
                name_threshold,
                np_threshold,
                pair_dy,
                include_support_details,
                expected_names,
                excluded_names,
                require_np_match,
                _force_full_list_ocr=True,
            )
        return result

    diag["fragmentCount"] = int(len(raw))

    name_cands: list[dict] = []
    np_cands: list[dict] = []
    fragments: list[dict] = []
    for box, text, conf in raw:
        # Map crop-local polygon to full-image normalized rect.
        pts = np.asarray(box, dtype=np.float32) + np.array(
            [rx, ry], dtype=np.float32
        )
        region = _poly_to_norm_rect(pts, w, h)

        ns, matched_name = _best_fuzzy_name(text, expected_name_candidates)
        is_excluded, excluded_score, excluded_name = _name_matches_excluded_variant(
            str(text),
            matched_name,
            ns,
            excluded_name_candidates,
        )
        if ns >= name_threshold and not is_excluded:
            name_cands.append(
                {
                    "text": str(text),
                    "score": float(ns),
                    "matchedName": matched_name,
                    "region": region,
                    "yc": region["y"] + region["h"] / 2.0,
                }
            )

        # Track the best NP fuzzy score for *every* fragment, not just
        # the ones above threshold. Sub-threshold scores are what the
        # debug UI renders to surface "OCR read this text and its best
        # NP match was 0.42 against '业已无法抵达的理想乡'" — the typical
        # smoking gun for bad mooncell translations vs. live game text.
        best_np_text: str = ""
        best_np_score: float = 0.0
        for npn in expected_np_names:
            if not npn:
                continue
            s = _fuzzy_score(text, npn)
            if s > best_np_score:
                best_np_score = float(s)
                best_np_text = npn
        if best_np_score >= np_threshold:
            np_cands.append(
                {
                    "text": str(text),
                    "score": best_np_score,
                    "matchedName": best_np_text,
                    "region": region,
                    "yc": region["y"] + region["h"] / 2.0,
                }
            )

        fragments.append(
            {
                "text": str(text),
                "region": region,
                "ocrConfidence": float(conf) if conf is not None else 0.0,
                "nameScore": float(ns),
                "matchedName": matched_name,
                "excludedNameScore": float(excluded_score),
                "excludedMatchedName": excluded_name,
                "excludedVariant": bool(is_excluded),
                "bestNpScore": float(best_np_score),
                "bestNpName": best_np_text,
            }
        )

    diag["nameCandidates"] = [
        {
            "text": c["text"],
            "score": c["score"],
            "matchedName": c["matchedName"],
            "region": c["region"],
        }
        for c in name_cands
    ]
    diag["npCandidates"] = [
        {
            "text": c["text"],
            "score": c["score"],
            "matchedName": c["matchedName"],
            "region": c["region"],
        }
        for c in np_cands
    ]
    diag["fragments"] = fragments

    if match_any_servant:
        # With no pinned servant, the confirm buttons provide stable row
        # anchors. Associate the recognized name/NP strips with each anchor
        # without applying a servant-name or NP-name filter; the runner can
        # then use the equipped CE as the sole selection requirement.
        rows: list[dict] = []
        for anchor, panel in zip(confirm_anchors, text_panels, strict=True):
            anchor_y = float(anchor.get("y", 0.0))
            if panel is None:
                panel = (anchor_y + SUPPORT_TEXT_PANEL_DEFAULT_TOP_DY, SUPPORT_TEXT_X)
            default_name, default_np = _support_row_text_regions(*panel)
            name_center = default_name["y"] + default_name["h"] / 2.0
            np_center = default_np["y"] + default_np["h"] / 2.0
            name_fragment = min(
                fragments,
                key=lambda item: abs(
                    float(item["region"]["y"]) + float(item["region"]["h"]) / 2.0 - name_center
                ),
                default=None,
            )
            if name_fragment is not None and abs(
                float(name_fragment["region"]["y"])
                + float(name_fragment["region"]["h"]) / 2.0
                - name_center
            ) > 0.045:
                name_fragment = None
            np_fragment = min(
                fragments,
                key=lambda item: abs(
                    float(item["region"]["y"]) + float(item["region"]["h"]) / 2.0 - np_center
                ),
                default=None,
            )
            if np_fragment is not None and abs(
                float(np_fragment["region"]["y"])
                + float(np_fragment["region"]["h"]) / 2.0
                - np_center
            ) > 0.045:
                np_fragment = None
            name_region = (
                name_fragment["region"]
                if name_fragment is not None
                else default_name
            )
            np_region = (
                np_fragment["region"]
                if np_fragment is not None
                else default_np
            )
            y0 = min(float(name_region["y"]), float(np_region["y"]))
            y1 = max(
                float(name_region["y"]) + float(name_region["h"]),
                float(np_region["y"]) + float(np_region["h"]),
            )
            row_x = float(list_region["x"])
            row_w = float(list_region["w"])
            rows.append(
                {
                    "rowRegion": {"x": row_x, "y": y0, "w": row_w, "h": y1 - y0},
                    "tap": {"x": row_x + row_w / 2.0, "y": (y0 + y1) / 2.0},
                    "nameText": str(name_fragment["text"]) if name_fragment is not None else "",
                    "nameScore": 1.0 if name_fragment is not None else 0.0,
                    "nameMatchedName": str(name_fragment["text"]) if name_fragment is not None else None,
                    "nameRegion": name_region,
                    "npText": str(np_fragment["text"]) if np_fragment is not None else "",
                    "npScore": 1.0 if np_fragment is not None else 0.0,
                    "npRegion": np_region,
                    "npMatchedName": str(np_fragment["text"]) if np_fragment is not None else "",
                }
            )
        rows.sort(key=lambda row: row["rowRegion"]["y"])
        _support_attach_score_anchors(store, img, rows, confirm_anchors)
        if include_support_details:
            _support_add_details(ocr_service, store, img, rows, fragments)
        return {"supports": rows, "diagnostics": diag}

    # Name-only fallback. We synthesize one row per above-threshold name
    # candidate (expanded horizontally to the full list region) instead
    # of returning ``[]`` whenever the strict pairing path can't run:
    #
    # 1. ``expected_np_names`` is empty — happens for CN servants whose
    #    Atlas JP NP names didn't survive the JP→CN translation step.
    # 2. ``expected_np_names`` is non-empty but no OCR fragment cleared
    #    ``np_threshold`` for any of them — happens when mooncell's
    #    ``name_cn`` for the NP doesn't match the in-game CN string
    #    (different official translation, different word order, etc.).
    #
    # Either way, blocking the run on a metadata bug we already know
    # about is worse than proceeding without the NP cross-check.
    # ``nameOnlyFallback`` + ``nameOnlyReason`` flag the degraded path
    # so the debug UI can warn the operator and the runner can decide
    # whether to still trust the row (e.g. by leaning harder on the CE
    # icon verification that runs after the row is selected).
    # ``npText`` / ``npScore`` / ``npMatchedName`` stay empty so a
    # consumer can always tell name-only rows apart from paired ones.
    if not name_cands:
        # No name match at all — there's nothing to fall back to.
        # Return empty supports with full diagnostics so the debug UI
        # can show the closest sub-threshold name fragment.
        return fallback_to_full_list({"supports": [], "diagnostics": diag})

    if require_np_match and (not expected_np_names or not np_cands):
        diag["nameOnlyReason"] = "npMatchRequired"
        return fallback_to_full_list({"supports": [], "diagnostics": diag})

    if not expected_np_names or not np_cands:
        diag["nameOnlyFallback"] = True
        diag["nameOnlyReason"] = (
            "noNpExpected" if not expected_np_names else "noNpAboveThreshold"
        )
        rows: list[dict] = []
        for nc in name_cands:
            nr = nc["region"]
            row_x = list_region["x"]
            row_w = list_region["w"]
            row_region = {
                "x": float(row_x),
                "y": float(nr["y"]),
                "w": float(row_w),
                "h": float(max(nr["h"], SUPPORT_NAME_ONLY_ROW_H)),
            }
            tap = {
                "x": float(row_x + row_w / 2.0),
                "y": float(nr["y"] + row_region["h"] / 2.0),
            }
            rows.append(
                {
                    "rowRegion": row_region,
                    "tap": tap,
                    "nameText": nc["text"],
                    "nameScore": float(nc["score"]),
                    "nameMatchedName": nc["matchedName"],
                    "nameRegion": nr,
                    "npText": "",
                    "npScore": 0.0,
                    "npRegion": dict(nr),
                    "npMatchedName": "",
                }
            )
        rows.sort(key=lambda s: s["rowRegion"]["y"])
        _support_attach_score_anchors(store, img, rows, confirm_anchors)
        if include_support_details:
            _support_add_details(ocr_service, store, img, rows, fragments)
        return {"supports": rows, "diagnostics": diag}

    # Greedy proximity pairing. Sort name candidates strongest-first so the
    # most confident name wins its NP if two names compete for the same one.
    name_cands_sorted = sorted(name_cands, key=lambda c: -c["score"])
    used_np: set[int] = set()
    supports: list[dict] = []
    for nc in name_cands_sorted:
        best_idx = -1
        best_dy = pair_dy
        best_score = -1.0
        for i, npc in enumerate(np_cands):
            if i in used_np:
                continue
            if not _support_np_can_pair_with_name(nc, npc):
                continue
            dy = abs(npc["yc"] - nc["yc"])
            if dy > pair_dy:
                continue
            # Prefer the closer fragment, breaking ties by NP score.
            if dy < best_dy - 1e-6 or (
                abs(dy - best_dy) <= 1e-6 and npc["score"] > best_score
            ):
                best_idx = i
                best_dy = dy
                best_score = npc["score"]
        if best_idx < 0:
            continue
        npc = np_cands[best_idx]
        used_np.add(best_idx)

        # Synthesize the row bbox: union of the two fragment rects,
        # expanded horizontally to the full list_region width so the tap
        # point lands on the visual row, not just on the text.
        nr = nc["region"]
        npr = npc["region"]
        y0 = min(nr["y"], npr["y"])
        y1 = max(nr["y"] + nr["h"], npr["y"] + npr["h"])
        row_x = list_region["x"]
        row_w = list_region["w"]
        row_region = {
            "x": float(row_x),
            "y": float(y0),
            "w": float(row_w),
            "h": float(y1 - y0),
        }
        tap = {
            "x": float(row_x + row_w / 2.0),
            "y": float((y0 + y1) / 2.0),
        }
        supports.append(
            {
                "rowRegion": row_region,
                "tap": tap,
                "nameText": nc["text"],
                "nameScore": float(nc["score"]),
                "nameMatchedName": nc["matchedName"],
                "nameRegion": nr,
                "npText": npc["text"],
                "npScore": float(npc["score"]),
                "npRegion": npr,
                "npMatchedName": npc["matchedName"],
            }
        )

    # Stable order: top-down so the runner can pick "first visible match".
    supports.sort(key=lambda s: s["rowRegion"]["y"])
    _support_attach_score_anchors(store, img, supports, confirm_anchors)
    if include_support_details:
        _support_add_details(ocr_service, store, img, supports, fragments)
    return fallback_to_full_list({"supports": supports, "diagnostics": diag})


def _support_parse_np_level_text(text: str) -> Optional[int]:
    normalized = unicodedata.normalize("NFKC", text)
    m = re.search(r"等级\s*([1-5])", normalized)
    if not m:
        # JP renders NP levels as ``Lv.5``. Whole-list OCR may lose the
        # narrow ``v``, read it as ``y``, or turn the dot into a comma.
        # Accept those observed variants while requiring a level prefix
        # and a final single digit (apart from NP-strength decorations).
        m = re.search(
            r"L\s*(?:[VY]\s*)?[.,]?\s*([1-5])(?=\D*$)",
            normalized,
            flags=re.IGNORECASE,
        )
    if m:
        return int(m.group(1))
    return None


def _support_parse_servant_level_text(text: str) -> Optional[int]:
    """Read the current level from ``Lv.120/120`` or ``等级120/120`` text.

    The crop is dedicated to the portrait's level label, so accepting the
    slash-less ``120`` fallback helps with OCR that drops ``Lv`` while the
    range guard prevents unrelated large numbers from becoming levels.
    """
    normalized = unicodedata.normalize("NFKC", str(text))
    match = re.search(
        r"(?:等级|L(?:V)?)\s*\.?\s*(\d{1,3})(?:\s*/\s*\d{1,3})?",
        normalized,
        flags=re.IGNORECASE,
    )
    if not match:
        # Chinese labels and digits are both word characters, so use digit boundaries.
        match = re.search(r"(?<!\d)(\d{1,3})\s*/\s*\d{1,3}(?!\d)", normalized)
    if not match:
        match = re.fullmatch(r"\s*(\d{1,3})\s*", normalized)
    if not match:
        return None
    level = int(match.group(1))
    return level if 1 <= level <= SUPPORT_SERVANT_LEVEL_MAX else None


def _support_extract_servant_level(ocr_service: OcrService, img: np.ndarray, row_region: dict) -> Optional[int]:
    """OCR the level label above the portrait for one matched support row."""
    ocr = ocr_service.get_ocr()
    if ocr is None:
        return None
    h, w = img.shape[:2]
    row_y = float(row_region.get("y", 0.0))
    x0 = max(0, int(round(SUPPORT_ROW_LEVEL_REGION_X * w)))
    y0 = max(0, int(round((row_y + SUPPORT_ROW_LEVEL_REGION_Y_OFFSET) * h)))
    x1 = min(w, int(round((SUPPORT_ROW_LEVEL_REGION_X + SUPPORT_ROW_LEVEL_REGION_W) * w)))
    y1 = min(h, int(round((row_y + SUPPORT_ROW_LEVEL_REGION_Y_OFFSET + SUPPORT_ROW_LEVEL_REGION_H) * h)))
    if x1 <= x0 or y1 <= y0:
        return None
    crop = img[y0:y1, x0:x1]
    if crop.size == 0:
        return None
    try:
        results, _elapsed = ocr(crop)
    except Exception:  # noqa: BLE001 - level OCR is an optional filter detail
        return None
    candidates = []
    for result in results or []:
        if len(result) < 3:
            continue
        level = _support_parse_servant_level_text(str(result[1]))
        if level is not None:
            candidates.append((float(result[2] or 0.0), level))
    if not candidates:
        return None
    return max(candidates, key=lambda item: item[0])[1]


def _support_extract_np_level(fragments: list[dict], row_region: dict, np_text: str = "") -> Optional[int]:
    from_np_text = _support_parse_np_level_text(np_text)
    if from_np_text is not None:
        return from_np_text
    y0 = float(row_region["y"]) - 0.02
    y1 = float(row_region["y"]) + float(row_region["h"]) + 0.04
    for fragment in fragments:
        region = fragment.get("region") or {}
        yc = float(region.get("y", 0.0)) + float(region.get("h", 0.0)) / 2.0
        if yc < y0 or yc > y1:
            continue
        text = str(fragment.get("text", ""))
        level = _support_parse_np_level_text(text)
        if level is not None:
            return level
    return None


def _support_crop(img: np.ndarray, region: dict) -> np.ndarray:
    h, w = img.shape[:2]
    rx = max(0, int(round(region["x"] * w)))
    ry = max(0, int(round(region["y"] * h)))
    rw = max(1, min(int(round(region["w"] * w)), w - rx))
    rh = max(1, min(int(round(region["h"] * h)), h - ry))
    return img[ry : ry + rh, rx : rx + rw]


def _support_find_score_anchors(img: np.ndarray) -> list[dict]:
    """Locate every "分值 +N" badge inside ``SUPPORT_SCORE_STRIP_REGION``.

    Returns one normalized bbox per visible support row. The badge is a
    saturated mid-blue compact rounded square with stacked "分值"/"+N"
    text; we threshold a fixed x-range in HSV (``SUPPORT_SCORE_HSV_*``)
    and scan rows from top to bottom. The first row with enough blue
    pixels starts the button body; x/w/h are fixed to the known
    score-button column. This avoids contour fragmentation when Grand
    rows expose only part of the blue body or when "+N/+N" text below the
    button adds separate blue-shadow fragments. Per-row duplicates are
    collapsed by y-NMS (``SUPPORT_SCORE_NMS_DY``).

    Pure grayscale Canny is unreliable here: the "X分钟前" /
    "友情点 +25" labels nearby produce stronger edges and overlap the
    score badge in the strip, while the badge's own outline is too low
    contrast against the support card background to be picked up
    consistently across resolutions.
    """
    h, w = img.shape[:2]
    if h == 0 or w == 0:
        return []
    strip = SUPPORT_SCORE_STRIP_REGION
    sx = max(0, int(round(SUPPORT_SCORE_SCAN_X * w)))
    sy = max(0, int(round(strip["y"] * h)))
    sw = max(1, min(int(round(SUPPORT_SCORE_SCAN_W * w)), w - sx))
    sh = max(1, min(int(round(strip["h"] * h)), h - sy))
    crop = img[sy : sy + sh, sx : sx + sw]
    if crop.size == 0:
        return []

    bgr = crop if crop.ndim == 3 else cv2.cvtColor(crop, cv2.COLOR_GRAY2BGR)
    hsv = cv2.cvtColor(bgr, cv2.COLOR_BGR2HSV)
    mask = cv2.inRange(
        hsv, np.array(SUPPORT_SCORE_HSV_LOW), np.array(SUPPORT_SCORE_HSV_HIGH)
    )
    kernel = cv2.getStructuringElement(cv2.MORPH_RECT, (3, 3))
    mask = cv2.morphologyEx(mask, cv2.MORPH_CLOSE, kernel)

    candidates: list[dict] = []
    min_blue = max(1, int(round(sw * SUPPORT_SCORE_SCAN_MIN_BLUE_FRACTION)))
    min_run = max(1, SUPPORT_SCORE_SCAN_MIN_RUN_ROWS)
    row_counts = np.count_nonzero(mask, axis=1)
    y = 0
    while y < len(row_counts):
        if row_counts[y] < min_blue:
            y += 1
            continue
        start = y
        while y < len(row_counts) and row_counts[y] >= min_blue:
            y += 1
        if y - start < min_run:
            continue
        candidates.append(
            {
                "x": SUPPORT_SCORE_ANCHOR_X,
                "y": (sy + start) / h,
                "w": SUPPORT_SCORE_ANCHOR_W,
                "h": SUPPORT_SCORE_ANCHOR_H,
            }
        )

    candidates.sort(key=lambda c: (c["y"], c["x"]))
    anchors: list[dict] = []
    for cand in candidates:
        cy = cand["y"] + cand["h"] / 2.0
        if any(
            abs(cy - (a["y"] + a["h"] / 2.0)) < SUPPORT_SCORE_NMS_DY for a in anchors
        ):
            continue
        anchors.append(cand)
    return anchors


def _pick_score_anchor_for_row(
    anchors: list[dict], row_region: dict
) -> Optional[dict]:
    if not anchors:
        return None
    row_top = float(row_region["y"])
    row_h = float(row_region["h"])
    y_min = row_top - SUPPORT_SCORE_ROW_MATCH_ABOVE_DY
    y_max = row_top + row_h + SUPPORT_SCORE_ROW_MATCH_BELOW_DY
    row_cy = row_top + row_h / 2.0
    in_window: list[dict] = []
    for anchor in anchors:
        anchor_cy = float(anchor["y"]) + float(anchor["h"]) / 2.0
        if y_min <= anchor_cy <= y_max:
            in_window.append(anchor)
    if not in_window:
        return None
    candidates = (
        [a for a in in_window if a.get("source") == "buttonTemplate"]
        or [a for a in in_window if a.get("source") == "button"]
        or in_window
    )
    best: Optional[dict] = None
    best_dist = float("inf")
    for anchor in candidates:
        anchor_cy = float(anchor["y"]) + float(anchor["h"]) / 2.0
        dist = abs(anchor_cy - row_cy)
        if dist < best_dist:
            best = anchor
            best_dist = dist
    return best


def _pick_confirm_button_anchor_for_row(
    anchors: list[dict], row_region: dict, frame_shape: tuple[int, int]
) -> Optional[dict]:
    if not anchors:
        return None
    expected_y = float(row_region["y"]) - SUPPORT_CONFIRM_BUTTON_TO_ROW_TOP_DY
    best: Optional[dict] = None
    best_dist = SUPPORT_CONFIRM_BUTTON_ROW_MATCH_TOLERANCE
    if _needs_low_resolution_compensation(frame_shape):
        best_dist += 0.5 / frame_shape[0]  # Button origin rounds to a whole pixel.
    for anchor in anchors:
        dist = abs(float(anchor["y"]) - expected_y)
        if dist <= best_dist:
            best = anchor
            best_dist = dist
    return best


def _support_find_confirm_button_template_anchors(store: TemplateStore, img: np.ndarray) -> list[dict]:
    """Locate the right-side "助战编队确认" buttons by template match."""
    tmpl = store.get_template(SUPPORT_CONFIRM_BUTTON_TEMPLATE)
    h, w = img.shape[:2]
    if h == 0 or w == 0:
        return []
    tmpl = store.scale_static_template_for_image(tmpl, img, SUPPORT_CONFIRM_BUTTON_TEMPLATE)
    region = SUPPORT_ROW_ANCHOR_REGION
    sx = max(0, int(round(region["x"] * w)))
    sy = max(0, int(round(region["y"] * h)))
    sw = max(1, min(int(round(region["w"] * w)), w - sx))
    sh = max(1, min(int(round(region["h"] * h)), h - sy))
    crop = img[sy : sy + sh, sx : sx + sw]
    if crop.size == 0:
        return []
    gray = cv2.cvtColor(crop, cv2.COLOR_BGR2GRAY) if crop.ndim == 3 else crop
    th, tw = tmpl.shape[:2]
    if tw > gray.shape[1] or th > gray.shape[0]:
        return []

    result = cv2.matchTemplate(gray, tmpl, cv2.TM_CCOEFF_NORMED)
    candidates: list[dict] = []
    while True:
        _, max_val, _, max_loc = cv2.minMaxLoc(result)
        score = float(max_val)
        if score < SUPPORT_CONFIRM_BUTTON_TEMPLATE_THRESHOLD:
            break
        x, y = max_loc
        candidates.append(
            {
                "x": (sx + x) / w,
                "y": (sy + y) / h,
                "w": tw / w,
                "h": th / h,
                "source": "buttonTemplate",
                "score": score,
            }
        )

        x0 = max(0, x - tw // 2)
        y0 = max(0, y - th // 2)
        x1 = min(result.shape[1], x + tw // 2)
        y1 = min(result.shape[0], y + th // 2)
        result[y0:y1, x0:x1] = -1.0

    candidates.sort(key=lambda c: (c["y"], c["x"]))
    return _dedupe_support_anchors(candidates)


def _support_find_confirm_button_shape_anchors(img: np.ndarray) -> list[dict]:
    """Locate the right-side "助战编队确认" button rectangles by shape."""
    h, w = img.shape[:2]
    if h == 0 or w == 0:
        return []
    region = SUPPORT_ROW_ANCHOR_REGION
    sx = max(0, int(round(region["x"] * w)))
    sy = max(0, int(round(region["y"] * h)))
    sw = max(1, min(int(round(region["w"] * w)), w - sx))
    sh = max(1, min(int(round(region["h"] * h)), h - sy))
    crop = img[sy : sy + sh, sx : sx + sw]
    if crop.size == 0:
        return []

    gray = cv2.cvtColor(crop, cv2.COLOR_BGR2GRAY) if crop.ndim == 3 else crop
    edges = cv2.Canny(cv2.GaussianBlur(gray, (3, 3), 0), 50, 150)
    edges = cv2.dilate(
        edges, cv2.getStructuringElement(cv2.MORPH_RECT, (3, 3)), iterations=1
    )
    contours, _ = cv2.findContours(edges, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)

    candidates: list[dict] = []
    for contour in contours:
        x, y, cw, ch = cv2.boundingRect(contour)
        nw = cw / w
        nh = ch / h
        aspect = cw / max(1, ch)
        if not (SUPPORT_CONFIRM_BUTTON_MIN_W <= nw <= SUPPORT_CONFIRM_BUTTON_MAX_W):
            continue
        if not (SUPPORT_CONFIRM_BUTTON_MIN_H <= nh <= SUPPORT_CONFIRM_BUTTON_MAX_H):
            continue
        if not (
            SUPPORT_CONFIRM_BUTTON_MIN_ASPECT
            <= aspect
            <= SUPPORT_CONFIRM_BUTTON_MAX_ASPECT
        ):
            continue
        if cv2.contourArea(contour) < SUPPORT_CONFIRM_BUTTON_MIN_AREA:
            continue
        candidates.append(
            {
                "x": (sx + x) / w,
                "y": (sy + y) / h,
                "w": nw,
                "h": nh,
                "source": "button",
            }
        )

    candidates.sort(key=lambda c: (c["y"], c["x"]))
    return _dedupe_support_anchors(candidates)


def _support_find_confirm_button_anchors(store: TemplateStore, img: np.ndarray) -> list[dict]:
    anchors = _support_find_confirm_button_template_anchors(store, img)
    if anchors:
        return anchors
    return _support_find_confirm_button_shape_anchors(img)


def _dedupe_support_anchors(candidates: list[dict]) -> list[dict]:
    anchors: list[dict] = []
    for cand in candidates:
        cy = cand["y"] + cand["h"] / 2.0
        duplicate_index = next(
            (
                index
                for index, anchor in enumerate(anchors)
                if abs(cy - (anchor["y"] + anchor["h"] / 2.0))
                < SUPPORT_SCORE_NMS_DY
            ),
            None,
        )
        if duplicate_index is not None:
            current_source = anchors[duplicate_index].get("source")
            cand_source = cand.get("source")
            if cand_source == "buttonTemplate" or (
                cand_source == "button"
                and current_source not in {"buttonTemplate", "button"}
            ):
                anchors[duplicate_index] = cand
            continue
        anchors.append(cand)
    return anchors


def _support_find_panel_anchors(img: np.ndarray) -> list[dict]:
    """Locate the right-side support row panels as a fallback.

    These panels are more stable than the score badge in Grand support
    mode: no overflowing numeric text, and their x column is fixed. The
    contour only provides the row's top edge; x/w/h are fixed from the
    known panel column so downstream geometry stays deterministic.
    """
    h, w = img.shape[:2]
    if h == 0 or w == 0:
        return []
    region = SUPPORT_ROW_ANCHOR_REGION
    sx = max(0, int(round(region["x"] * w)))
    sy = max(0, int(round(region["y"] * h)))
    sw = max(1, min(int(round(region["w"] * w)), w - sx))
    sh = max(1, min(int(round(region["h"] * h)), h - sy))
    crop = img[sy : sy + sh, sx : sx + sw]
    if crop.size == 0:
        return []

    bgr = crop if crop.ndim == 3 else cv2.cvtColor(crop, cv2.COLOR_GRAY2BGR)
    hsv = cv2.cvtColor(bgr, cv2.COLOR_BGR2HSV)
    mask = cv2.inRange(
        hsv, np.array(SUPPORT_SCORE_HSV_LOW), np.array(SUPPORT_SCORE_HSV_HIGH)
    )
    kernel = cv2.getStructuringElement(cv2.MORPH_RECT, (5, 5))
    mask = cv2.morphologyEx(mask, cv2.MORPH_CLOSE, kernel)
    contours, _ = cv2.findContours(mask, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)

    candidates: list[dict] = []
    for contour in contours:
        x, y, cw, ch = cv2.boundingRect(contour)
        nw = cw / w
        nh = ch / h
        if nw < SUPPORT_ROW_ANCHOR_MIN_W or nh < SUPPORT_ROW_ANCHOR_MIN_H:
            continue
        if cv2.contourArea(contour) < SUPPORT_ROW_ANCHOR_MIN_AREA:
            continue
        candidates.append(
            {
                "x": SUPPORT_ROW_ANCHOR_X,
                "y": (sy + y) / h,
                "w": SUPPORT_ROW_ANCHOR_W,
                "h": nh,
                "source": "panel",
            }
        )

    candidates.sort(key=lambda c: (c["y"], c["x"]))
    return _dedupe_support_anchors(candidates)


def _support_find_row_anchors(store: TemplateStore, img: np.ndarray) -> list[dict]:
    buttons = _support_find_confirm_button_anchors(store, img)
    panels = _support_find_panel_anchors(img)
    return _dedupe_support_anchors(
        sorted(buttons + panels, key=lambda c: (c["y"], c["x"]))
    )


def _support_grand_badge_scores_per_anchor(
    store: TemplateStore,
    img: np.ndarray, button_anchors: list[dict]
) -> list[Optional[float]]:
    """Per-row scores for the Grand layout's red craft-essence icon.

    Project a small search ROI from each confirm-button anchor, resize
    the shared template to the current frame's normalized icon size,
    and return its best TM_CCOEFF_NORMED score. A float is a completed
    probe; None means the ROI is too clipped to fit the template.
    Only this fixed row position can establish Grand visibility; a
    matching icon elsewhere on the screen is not sufficient.
    """
    h, w = img.shape[:2]
    scores: list[Optional[float]] = [None] * len(button_anchors)
    if h == 0 or w == 0 or not button_anchors:
        return scores
    template = store.get_template(SUPPORT_GRAND_BADGE_TEMPLATE)
    target_tw = max(1, int(round(SUPPORT_GRAND_BADGE_W * w)))
    target_th = max(1, int(round(SUPPORT_GRAND_BADGE_H * h)))
    if target_tw <= 1 or target_th <= 1:
        return scores
    scaled_template = cv2.resize(
        template, (target_tw, target_th), interpolation=cv2.INTER_AREA
    )
    pad_x_px = int(round(SUPPORT_GRAND_BADGE_ROI_PAD_X * w))
    pad_y_px = int(round(SUPPORT_GRAND_BADGE_ROI_PAD_Y * h))
    for i, anchor in enumerate(button_anchors):
        try:
            ax = float(anchor["x"])
            ay = float(anchor["y"])
        except (KeyError, TypeError, ValueError):
            continue
        # Top-left of the expected badge in pixels, then expanded by
        # the slack pad in each direction so matchTemplate has room
        # to slide and absorb minor frame-to-frame jitter.
        badge_left_px = int(round((ax + SUPPORT_GRAND_BADGE_DX) * w))
        badge_top_px = int(round((ay + SUPPORT_GRAND_BADGE_DY) * h))
        x0 = max(0, badge_left_px - pad_x_px)
        y0 = max(0, badge_top_px - pad_y_px)
        x1 = min(w, badge_left_px + target_tw + pad_x_px)
        y1 = min(h, badge_top_px + target_th + pad_y_px)
        if x1 - x0 < target_tw or y1 - y0 < target_th:
            continue
        roi = img[y0:y1, x0:x1]
        if roi.size == 0:
            continue
        # Templates are stored grayscale (see ``_load_templates``), so
        # match the ROI's channel count or matchTemplate refuses with
        # a type-mismatch assert.
        if roi.ndim == 3:
            roi = cv2.cvtColor(roi, cv2.COLOR_BGR2GRAY)
        result = cv2.matchTemplate(roi, scaled_template, cv2.TM_CCOEFF_NORMED)
        scores[i] = float(result.max())
    return scores


def _support_grand_section_visible_from_scores(
    scores: Optional[list[Optional[float]]],
) -> Optional[bool]:
    """Aggregate the per-anchor scores into the runner's "is the Grand
    section still on screen?" bool. ``None`` flows through when no
    probe result was supplied. When no anchor cleared the
    threshold, returns ``False`` — that's the runner's "section
    exhausted" signal and is what lets it stop scrolling early."""
    if scores is None:
        return None
    return any(
        s is not None and s >= SUPPORT_GRAND_BADGE_MATCH_THRESHOLD for s in scores
    )


def _support_skill_slots_from_anchor(anchor: dict, panel: Optional[str]) -> list[dict]:
    offsets = (
        SUPPORT_SCORE_TO_SKILL_OFFSETS_APPEND
        if panel == "append"
        else SUPPORT_SCORE_TO_SKILL_OFFSETS_OWNED
    )
    ax = float(anchor["x"]) + float(anchor["w"]) / 2.0
    ay = float(anchor["y"]) + float(anchor["h"]) / 2.0
    return [
        {
            "x": ax + dx - SUPPORT_SCORE_SLOT_W / 2.0,
            "y": ay + SUPPORT_SCORE_TO_SKILL_DY - SUPPORT_SCORE_SLOT_H / 2.0,
            "w": SUPPORT_SCORE_SLOT_W,
            "h": SUPPORT_SCORE_SLOT_H,
        }
        for dx in offsets
    ]


def _support_score_anchor_from_row_anchor(anchor: dict) -> dict:
    dy = (
        SUPPORT_BUTTON_ANCHOR_TO_SCORE_TOP_DY
        if anchor.get("source") in {"buttonTemplate", "button"}
        else SUPPORT_PANEL_ANCHOR_TO_SCORE_TOP_DY
    )
    return {
        "x": SUPPORT_SCORE_ANCHOR_X,
        "y": float(anchor["y"]) + dy,
        "w": SUPPORT_SCORE_ANCHOR_W,
        "h": SUPPORT_SCORE_ANCHOR_H,
    }


def _support_parse_score_text(text: str) -> tuple[Optional[int], Optional[int]]:
    """Parse one ordinary ``+N`` or Grand ``+N/+N`` support score line."""
    normalized = str(text).translate(str.maketrans("０１２３４５６７８９", "0123456789"))
    values = [int(value) for value in re.findall(r"\d{1,3}", normalized)]
    if not values:
        return None, None
    star_map_score = values[0]
    if not 0 <= star_map_score <= SUPPORT_STAR_MAP_SCORE_MAX:
        return None, None
    grand_star_map_score = values[1] if len(values) >= 2 else None
    if grand_star_map_score is not None and not (
        0 <= grand_star_map_score <= SUPPORT_GRAND_STAR_MAP_SCORE_MAX
    ):
        grand_star_map_score = None
    return star_map_score, grand_star_map_score


def _support_parse_score_segment(
    text: str, maximum: int, *, take_last: bool = False
) -> Optional[int]:
    normalized = str(text).translate(str.maketrans("０１２３４５６７８９", "0123456789"))
    values = re.findall(r"\d{1,3}", normalized)
    if not values:
        return None
    value = int(values[-1] if take_last else values[0])
    return value if 0 <= value <= maximum else None


def _support_read_grand_score_segments(
    ocr, value_crop: np.ndarray
) -> tuple[Optional[int], Optional[int]]:
    """Read Grand score values separately so the slash cannot become a digit."""
    width = value_crop.shape[1]
    left_x1 = max(1, min(width, int(round(SUPPORT_SCORE_GRAND_LEFT_X1 * width))))
    right_x0 = max(0, min(width - 1, int(round(SUPPORT_SCORE_GRAND_RIGHT_X0 * width))))
    try:
        # Run these independently. RapidOCR normalizes a recognition batch to
        # its widest aspect ratio; mixing the two segments can make the slash
        # remnant in the left crop look like an extra ``1`` again.
        left_results, _left_elapsed = ocr.text_recognizer([value_crop[:, :left_x1]])
        right_results, _right_elapsed = ocr.text_recognizer([value_crop[:, right_x0:]])
        if not left_results or not right_results:
            return None, None
        left = _support_parse_score_segment(
            left_results[0][0], SUPPORT_STAR_MAP_SCORE_MAX
        )
        right = _support_parse_score_segment(
            right_results[0][0], SUPPORT_GRAND_STAR_MAP_SCORE_MAX, take_last=True
        )
        return left, right
    except (AttributeError, IndexError, TypeError, ValueError):
        return None, None


def _support_read_score_info(ocr_service: OcrService, img: np.ndarray, row_anchor: dict) -> dict:
    """Read the concrete support score(s) projected from a row button anchor."""
    region = _support_score_anchor_from_row_anchor(row_anchor)
    crop = _support_crop(img, region)
    info = {
        "starMapScore": None,
        "grandStarMapScore": None,
        "scoreText": "",
        "scoreConfidence": 0.0,
        "scoreRegion": dict(region),
    }
    if crop.size == 0:
        return info
    h = crop.shape[0]
    y0 = max(0, min(h, int(SUPPORT_SCORE_VALUE_Y0 * h)))
    y1 = max(y0 + 1, min(h, int(SUPPORT_SCORE_VALUE_Y1 * h)))
    value_crop = crop[y0:y1, :]
    if value_crop.size == 0:
        return info

    ocr = ocr_service.get_ocr()
    if ocr is None:
        return info
    try:
        results, _elapsed = ocr.text_recognizer([value_crop])
        if results:
            text, confidence = results[0]
            info["scoreText"] = str(text)
            info["scoreConfidence"] = float(confidence)
    except (AttributeError, IndexError, TypeError, ValueError):
        # Keep the support row usable if a future OCR backend does not expose
        # RapidOCR's recognition-only entry point.
        return info

    star_map_score, grand_star_map_score = _support_parse_score_text(
        info["scoreText"]
    )
    if grand_star_map_score is not None:
        split_star_map_score, split_grand_star_map_score = (
            _support_read_grand_score_segments(ocr, value_crop)
        )
        if split_star_map_score is not None and split_grand_star_map_score is not None:
            star_map_score = split_star_map_score
            grand_star_map_score = split_grand_star_map_score
    info["starMapScore"] = star_map_score
    info["grandStarMapScore"] = grand_star_map_score
    return info


def _support_panel_kind_from_anchor(
    img: np.ndarray, anchor: dict
) -> Optional[str]:
    """Return ``"append"``/``"owned"``/``None`` by sampling the
    append-only slot beside the score badge.

    The slot at ``SUPPORT_SCORE_PANEL_PROBE_DX`` (-0.037) only carries
    a coloured icon on append rows; on owned rows the same coordinates
    fall on the desaturated panel background. Mean saturation cleanly
    separates the two on every checked-in support fixture.
    """
    h, w = img.shape[:2]
    if h == 0 or w == 0:
        return None
    ax = float(anchor["x"]) + float(anchor["w"]) / 2.0
    ay = float(anchor["y"]) + float(anchor["h"]) / 2.0
    cx = ax + SUPPORT_SCORE_PANEL_PROBE_DX
    cy = ay + SUPPORT_SCORE_PANEL_PROBE_DY
    pw = SUPPORT_SCORE_PANEL_PROBE_W
    ph = SUPPORT_SCORE_PANEL_PROBE_H
    x0 = max(0, int(round((cx - pw / 2.0) * w)))
    y0 = max(0, int(round((cy - ph / 2.0) * h)))
    x1 = min(w, int(round((cx + pw / 2.0) * w)))
    y1 = min(h, int(round((cy + ph / 2.0) * h)))
    if x1 <= x0 or y1 <= y0:
        return None
    crop = img[y0:y1, x0:x1]
    if crop.size == 0 or crop.ndim != 3:
        return None
    hsv = cv2.cvtColor(crop, cv2.COLOR_BGR2HSV)
    sat_mean = float(hsv[:, :, 1].mean())
    if sat_mean >= SUPPORT_SCORE_PANEL_APPEND_MIN_SAT:
        return "append"
    if sat_mean <= SUPPORT_SCORE_PANEL_OWNED_MAX_SAT:
        return "owned"
    return None


def _support_find_skill_slots(store: TemplateStore, img: np.ndarray, row_region: dict) -> list[dict]:
    """Derive skill-icon slot rectangles for ``row_region`` by anchoring
    on the row's right-side "助战编队确认" button, then projecting the
    fixed score-badge / skill-icon coordinates from that button top.
    Returns ``[]`` when no anchor matches the row — callers should treat
    that as "skills not recognised" rather than falling back to fixed
    coordinates.
    """
    anchors = _support_find_confirm_button_anchors(store, img)
    row_anchor = _pick_confirm_button_anchor_for_row(anchors, row_region, img.shape[:2])
    if row_anchor is None:
        return []
    anchor = _support_score_anchor_from_row_anchor(row_anchor)
    panel = _support_panel_kind_from_anchor(img, anchor)
    return _support_skill_slots_from_anchor(anchor, panel)


def _support_attach_score_anchors(
    store: TemplateStore,
    img: np.ndarray,
    rows: list[dict],
    anchors: Optional[list[dict]] = None,
) -> None:
    # Both public row anchors and skill slots require a visible confirm button.
    if anchors is None:
        anchors = _support_find_confirm_button_anchors(store, img)
    if not anchors:
        return
    for row in rows:
        row_region = row.get("rowRegion") or {}
        anchor = _pick_confirm_button_anchor_for_row(anchors, row_region, img.shape[:2])
        if anchor is not None:
            row["scoreAnchor"] = anchor


def _support_level_template_refs(store: TemplateStore) -> list[tuple[int, np.ndarray]]:
    refs: list[tuple[int, np.ndarray]] = []
    for digit in range(1, 10):
        tmpl = store.get_template(_digit_template_key(digit, "digit/digit_", ""))
        _, mask = cv2.threshold(tmpl, 180, 255, cv2.THRESH_BINARY)
        refs.append((digit, mask))
    return refs


def _support_dedicated_level_template_refs(store: TemplateStore) -> list[tuple[int, np.ndarray]]:
    refs: list[tuple[int, np.ndarray]] = []
    for level in range(1, 10):
        tmpl = store.get_template(f"digit-type-3/{level}")
        if len(tmpl.shape) == 3:
            tmpl = cv2.cvtColor(tmpl, cv2.COLOR_BGR2GRAY)
        _, mask = cv2.threshold(tmpl, 180, 255, cv2.THRESH_BINARY)
        refs.append((level, mask))
    return refs


def _support_dedicated_digit_template(store: TemplateStore, digit: int) -> Optional[np.ndarray]:
    tmpl = store.get_template(f"digit-type-3/{digit}")
    if len(tmpl.shape) == 3:
        tmpl = cv2.cvtColor(tmpl, cv2.COLOR_BGR2GRAY)
    _, mask = cv2.threshold(tmpl, 180, 255, cv2.THRESH_BINARY)
    return mask


def _support_digit_template_mask(store: TemplateStore, digit: int) -> Optional[np.ndarray]:
    tmpl = store.get_template(_digit_template_key(digit, "digit/digit_", ""))
    _, mask = cv2.threshold(tmpl, 180, 255, cv2.THRESH_BINARY)
    return mask


def _support_template_match_score(glyph: np.ndarray, ref: np.ndarray) -> float:
    best_score = 0.0
    for scale in np.linspace(0.35, 1.25, 19):
        tw = max(3, int(round(ref.shape[1] * scale)))
        th = max(6, int(round(ref.shape[0] * scale)))
        if tw > glyph.shape[1] or th > glyph.shape[0]:
            continue
        resized = cv2.resize(ref, (tw, th), interpolation=cv2.INTER_AREA)
        score = float(cv2.matchTemplate(glyph, resized, cv2.TM_CCOEFF_NORMED).max())
        if score > best_score:
            best_score = score
    return best_score


def _support_skill_level_glyph(
    icon: np.ndarray, roi: dict = SUPPORT_SKILL_LEVEL_DIGIT_ROI
) -> Optional[np.ndarray]:
    if icon.size == 0:
        return None
    ih, iw = icon.shape[:2]
    x0 = max(0, int(round(roi["x"] * iw)))
    y0 = max(0, int(round(roi["y"] * ih)))
    x1 = min(iw, int(round((roi["x"] + roi["w"]) * iw)))
    y1 = min(ih, int(round((roi["y"] + roi["h"]) * ih)))
    if x1 <= x0 or y1 <= y0:
        return None
    crop = icon[y0:y1, x0:x1]
    hsv = cv2.cvtColor(crop, cv2.COLOR_BGR2HSV)
    mask = ((hsv[:, :, 1] < 95) & (hsv[:, :, 2] > 150)).astype("uint8") * 255
    ys, xs = np.where(mask > 0)
    if len(xs) == 0:
        return None
    return mask[
        max(0, int(ys.min()) - 1) : min(mask.shape[0], int(ys.max()) + 2),
        max(0, int(xs.min()) - 1) : min(mask.shape[1], int(xs.max()) + 2),
    ]


def _support_match_level_refs(
    glyph: np.ndarray, refs: list[tuple[int, np.ndarray]]
) -> tuple[Optional[int], float, float]:
    best_level: Optional[int] = None
    best_score = 0.0
    second_score = 0.0
    for level, ref in refs:
        score = _support_template_match_score(glyph, ref)
        if score > best_score:
            second_score = best_score
            best_level = level
            best_score = score
        elif score > second_score:
            second_score = score
    return best_level, float(best_score), float(second_score)


def _support_ten_template_score(store: TemplateStore, glyph: np.ndarray) -> float:
    one = _support_digit_template_mask(store, 1)
    zero = _support_digit_template_mask(store, 0)
    if one is None or zero is None:
        return 0.0
    h = max(one.shape[0], zero.shape[0])
    one = cv2.resize(one, (one.shape[1], h), interpolation=cv2.INTER_NEAREST)
    zero = cv2.resize(zero, (zero.shape[1], h), interpolation=cv2.INTER_NEAREST)
    best_score = 0.0
    for gap in range(0, 11):
        ref = np.concatenate([one, np.zeros((h, gap), dtype="uint8"), zero], axis=1)
        best_score = max(best_score, _support_template_match_score(glyph, ref))
    return best_score


def _support_has_zero_component(mask: np.ndarray) -> bool:
    count, _labels, stats, _centroids = cv2.connectedComponentsWithStats(mask, 8)
    min_x = mask.shape[1] * 0.32
    min_w = mask.shape[1] * 0.10
    min_h = mask.shape[0] * 0.22
    for idx in range(1, count):
        x, _y, w, h, area = [int(v) for v in stats[idx]]
        if x >= min_x and w >= min_w and h >= min_h and area >= 24:
            return True
    return False


def _read_support_skill_level_info_from_icon(store: TemplateStore, icon: np.ndarray) -> dict:
    info = {"level": None, "score": 0.0, "source": ""}
    if icon.size == 0:
        return info

    glyph = _support_skill_level_glyph(icon, SUPPORT_SKILL_LEVEL_DIGIT_ROI)
    dedicated_refs = _support_dedicated_level_template_refs(store)

    zero_ref = _support_dedicated_digit_template(store, 0)
    zero_glyphs = [
        _support_skill_level_glyph(icon, SUPPORT_SKILL_LEVEL_ZERO_ROI),
        _support_skill_level_glyph(icon, SUPPORT_SKILL_LEVEL_ZERO_WIDE_ROI),
    ]
    if zero_ref is not None and dedicated_refs and glyph is not None:
        zero_score = max(
            (
                _support_template_match_score(zero_glyph, zero_ref)
                for zero_glyph in zero_glyphs
                if zero_glyph is not None
            ),
            default=0.0,
        )
        level, score, second_score = _support_match_level_refs(glyph, dedicated_refs)
        if (
            zero_score >= SUPPORT_SKILL_LEVEL_ZERO_MIN_SCORE
            and level == 1
            and score >= SUPPORT_SKILL_LEVEL_DEDICATED_MIN_SCORE
            and score - second_score >= SUPPORT_SKILL_LEVEL_DEDICATED_MIN_MARGIN
        ):
            return {"level": 10, "score": float(zero_score), "source": "support_template10"}

    if glyph is None:
        return info

    if dedicated_refs:
        level, score, second_score = _support_match_level_refs(glyph, dedicated_refs)
        if (
            level is not None
            and score >= SUPPORT_SKILL_LEVEL_DEDICATED_MIN_SCORE
            and score - second_score >= SUPPORT_SKILL_LEVEL_DEDICATED_MIN_MARGIN
        ):
            return {"level": level, "score": float(score), "source": "support_template"}

    ten_score = _support_ten_template_score(store, glyph)
    if ten_score >= SUPPORT_SKILL_LEVEL_TEN_MIN_SCORE and _support_has_zero_component(glyph):
        return {"level": 10, "score": float(ten_score), "source": "template10"}

    best_digit, best_score, second_score = _support_match_level_refs(
        glyph, _support_level_template_refs(store)
    )
    if (
        best_digit is not None
        and best_score >= SUPPORT_SKILL_LEVEL_MIN_SCORE
        and best_score - second_score >= SUPPORT_SKILL_LEVEL_GENERIC_MIN_MARGIN
    ):
        return {"level": best_digit, "score": float(best_score), "source": "template"}
    return {"level": None, "score": float(best_score), "source": "template"}


def _support_read_skill_level_info(store: TemplateStore, img: np.ndarray, slot_region: dict) -> dict:
    icon = _support_crop(img, slot_region)
    info = _read_support_skill_level_info_from_icon(store, icon)
    if _needs_low_resolution_compensation(img.shape[:2]) and icon.size and info["level"] in (None, 1):
        enlarged = cv2.resize(icon, None, fx=2, fy=2, interpolation=cv2.INTER_CUBIC)
        retry = _read_support_skill_level_info_from_icon(store, enlarged)
        # Both ten matchers require independent evidence for the trailing zero.
        if retry["level"] == 10 or (info["level"] is None and retry["level"] is not None):
            info = {**retry, "source": retry["source"] + "_2x"}
    return {
        "level": info["level"],
        "score": info["score"],
        "source": info["source"],
        "region": dict(slot_region),
    }


def _support_extract_skill_details(store: TemplateStore, img: np.ndarray, row_region: dict) -> tuple[Optional[str], list[Optional[int]], list[Optional[int]]]:
    panel, skill_levels, append_levels, _diagnostics = _support_extract_skill_details_with_diagnostics(store, img, row_region)
    return panel, skill_levels, append_levels


def _support_extract_skill_details_with_diagnostics(
    store: TemplateStore,
    img: np.ndarray, row_region: dict
) -> tuple[Optional[str], list[Optional[int]], list[Optional[int]], list[dict]]:
    slots = _support_find_skill_slots(store, img, row_region)
    if not slots:
        return None, [], [], []
    # ``_support_find_skill_slots`` already resolved the panel kind via
    # ``_support_panel_kind_from_anchor`` and emitted the matching
    # number of slots (3 owned / 5 append), so the slot count is the
    # source of truth here — that keeps panel and slot count from ever
    # disagreeing while still letting tests monkey-patch the slot
    # finder to inject canned slot lists.
    panel = "append" if len(slots) == 5 else "owned"

    expected = 5 if panel == "append" else 3
    infos = [_support_read_skill_level_info(store, img, slot) for slot in slots[:expected]]
    while len(infos) < expected:
        infos.append({"level": None, "score": 0.0, "source": "missing", "region": {}})
    levels = [info["level"] for info in infos]
    if panel == "append":
        return "append", [], levels, infos
    return "owned", levels, [], infos


def _support_add_details(ocr_service: OcrService, store: TemplateStore, img: np.ndarray, rows: list[dict], fragments: list[dict]) -> None:
    for row in rows:
        row_region = row.get("rowRegion") or {}
        score_anchor = row.get("scoreAnchor")
        if score_anchor:
            row.update(_support_read_score_info(ocr_service, img, score_anchor))
        row["npLevel"] = _support_extract_np_level(
            fragments, row_region, str(row.get("npText", ""))
        )
        row["servantLevel"] = _support_extract_servant_level(ocr_service, img, row_region)
        panel, skill_levels, append_levels, skill_diagnostics = (
            _support_extract_skill_details_with_diagnostics(store, img, row_region)
        )
        row["skillPanel"] = panel
        row["skillLevels"] = skill_levels
        row["appendSkillLevels"] = append_levels
        row["skillLevelDiagnostics"] = skill_diagnostics


# The bundled card_ce.png assets (under ``assets/ces/{id}/``) are a uniform
# 150x68 with a decorative top/bottom frame and a right-side gradient that
# the support-select screen crops away when it renders the CE overlay on a
# face card. Drop the same strips before matching so the template covers
# only the inner art that actually appears on screen, otherwise
# matchTemplate has to find the inner art inside the framed template and
# the score collapses.
CE_TEMPLATE_TOP_CROP = 13
CE_TEMPLATE_BOTTOM_CROP = 13
CE_TEMPLATE_RIGHT_CROP = 0


# On-screen size of the support-row CE icon, expressed as fractions of the
# full screenshot dimensions. Reference data point: at 2560×1440 the icon
# renders at 312×88 px (312/2560 ≈ 0.122, 88/1440 ≈ 0.061). FGO scales
# the support UI proportionally, so these fractions hold across the
# common emulator/native resolutions and we resize the template to
# exactly this pixel size before running ``cv2.matchTemplate``. Doing
# this also implicitly corrects the small (~3%) aspect-ratio mismatch
# between the cropped template (150/42 = 3.571) and the on-screen icon
# (312/88 = 3.545).
CE_ICON_W_FRAC = 312.0 / 2560.0
CE_ICON_H_FRAC = 88.0 / 1440.0
CE_MLB_ICON_TEMPLATE = "shared/icon_mlb_mark"


CE_GRAND_BOND_TEMPLATE = "shared/icon_grand_bond_ce"


CE_GRAND_BOND_NP_TEMPLATE = "shared/icon_grand_bond_ce_np"


CE_DECORATION_ICON_THRESHOLD = 0.70


# Partial artwork crops provide a fallback for additional occlusion. They
# still require the full artwork's sanity gate so a small similar patch
# cannot match a different CE by itself.
CE_OCCLUSION_CENTER_LEFT_CROP_PX = 26
CE_OCCLUSION_CENTER_RIGHT_CROP_PX = 30
CE_OCCLUSION_TOP_RIGHT_LEFT_CROP_PX = 26
CE_OCCLUSION_TOP_RIGHT_BOTTOM_CROP_PX = 22
CE_OCCLUSION_SAFE_MIN_FULL_SCORE = 0.60


# Ordinary CE strips carry an event badge / bonus text at bottom-left and
# the MLB star at bottom-right. Ignore only those corners in the full
# artwork check, keeping about 75% of the picture for the sanity gate.
# Fractions are relative to the resized template, independent of frame size.
CE_FULL_ARTWORK_OCCLUSIONS = (
    {"x": 0.0, "y": 0.60, "w": 0.40, "h": 0.40},
    {"x": 0.82, "y": 0.50, "w": 0.18, "h": 0.50},
)


# In Grand Saber rows the bond / bondNp slot renders the CE artwork at the
# asset's native ~2.2:1 aspect ratio centered inside the wider 3.45:1 slot
# rect (~317×92 px at 2560-wide). The side margins (~57 px each, ≈18% of
# the slot width) carry decorative overlays — the orb / throne icon at the
# left and the MLB star at the right. Including those margins in the
# artwork search drives ``cv2.matchTemplate`` against bright outliers that
# don't exist in ``card_ce.png`` and the correlation collapses to ~0.05
# even when the asset and the on-screen thumbnail come from the same
# source image. Bond mode searches the inset using both a smaller template
# for narrow thumbnails and a crop at the original scale for full-width
# thumbnails. Icon checks use the original slot so they can see the overlays.
BOND_CE_ARTWORK_INSET_FRAC = 0.18


# Even after the inset, the bond CE artwork match runs over a narrower
# search area with the dim, low-feature dark-sky backgrounds typical of
# bond CEs. Empirically the *correct* asset on Iori's row scores ~0.71
# while the next-best competitor sits around ~0.69, so the standard 0.70
# threshold can flip with sub-pixel rendering jitter even when the right
# CE is on screen. Relax the artwork threshold to 0.65 only for bond
# slots; the decoration-icon check (≥0.97 on a hit) still carries the
# main confidence signal, and 0.65 leaves a comfortable headroom above
# the typical right-asset score.
BOND_CE_ARTWORK_THRESHOLD = 0.65


def _load_ce_template(
    store: TemplateStore,
    path: str, target_w: int, target_h: int
) -> np.ndarray:
    """Load a CE icon template, drop alpha, grayscale, trim the framed
    top/bottom + right strips, and resize to **exactly** ``target_w`` x
    ``target_h`` (no aspect-ratio preservation — both axes are forced so
    the template matches the on-screen icon dimensions). Cached per
    ``(path, target_w, target_h)`` so repeated row checks pay the
    read/resize cost only once."""
    key = (path, target_w, target_h)
    cached = store.ce_template_cache.get(key)
    if cached is not None:
        return cached

    raw = _read_template_image(path, cv2.IMREAD_UNCHANGED)
    if raw.ndim == 3 and raw.shape[2] == 4:
        bgr = raw[:, :, :3]
        alpha = raw[:, :, 3:4].astype(np.float32) / 255.0
        composed = (bgr.astype(np.float32) * alpha).astype(np.uint8)
        gray = cv2.cvtColor(composed, cv2.COLOR_BGR2GRAY)
    elif raw.ndim == 3:
        gray = cv2.cvtColor(raw, cv2.COLOR_BGR2GRAY)
    else:
        gray = raw

    # Trim the decorative frame (top/bottom) and the right-side gradient.
    # Each strip is clamped to a third of its respective dimension so we
    # never over-crop a non-standard template (defensive — the bundled
    # assets are uniformly 150x68 today).
    h_full, w_full = gray.shape[:2]
    max_v_strip = max(0, h_full // 3)
    top = min(CE_TEMPLATE_TOP_CROP, max_v_strip)
    bot = min(CE_TEMPLATE_BOTTOM_CROP, max_v_strip)
    max_h_strip = max(0, w_full // 3)
    right = min(CE_TEMPLATE_RIGHT_CROP, max_h_strip)
    new_h = h_full - top - bot
    new_w = w_full - right
    if new_h > 0 and new_w > 0 and (top + bot + right) > 0:
        gray = gray[top : h_full - bot, : w_full - right]

    if target_w > 0 and target_h > 0 and (
        gray.shape[1] != target_w or gray.shape[0] != target_h
    ):
        gray = cv2.resize(
            gray, (target_w, target_h), interpolation=cv2.INTER_AREA
        )

    store.ce_template_cache[key] = gray
    return gray


def _ce_full_artwork_mask(tmpl: np.ndarray) -> np.ndarray:
    """Exclude UI decorations without dropping the full-width artwork context."""
    h, w = tmpl.shape[:2]
    mask = np.full((h, w), 255, dtype=np.uint8)
    for region in CE_FULL_ARTWORK_OCCLUSIONS:
        x0 = int(round(region["x"] * w))
        y0 = int(round(region["y"] * h))
        x1 = int(round((region["x"] + region["w"]) * w))
        y1 = int(round((region["y"] + region["h"]) * h))
        mask[y0:y1, x0:x1] = 0
    return mask


def _ce_artwork_match_templates(tmpl: np.ndarray) -> list[tuple[str, np.ndarray]]:
    """Return full and occlusion-safe CE artwork templates.

    The full template stays first for the normal path. Later variants crop
    the template to regions that avoid the event-bonus badge in the lower-left
    corner, while staying large enough to preserve CE-specific artwork.
    """
    h, w = tmpl.shape[:2]
    variants = [("full", tmpl)]

    min_w = max(8, int(round(w * 0.45)))
    min_h = max(8, int(round(h * 0.45)))

    center_left = min(CE_OCCLUSION_CENTER_LEFT_CROP_PX, max(0, w - 1))
    center_right = min(
        CE_OCCLUSION_CENTER_RIGHT_CROP_PX, max(0, w - center_left - 1)
    )
    center_x1 = w - center_right
    if center_x1 - center_left >= min_w:
        variants.append(
            (
                "center",
                tmpl[:, center_left:center_x1],
            )
        )

    top_right_left = min(CE_OCCLUSION_TOP_RIGHT_LEFT_CROP_PX, max(0, w - 1))
    top_right_bottom = min(CE_OCCLUSION_TOP_RIGHT_BOTTOM_CROP_PX, max(0, h - 1))
    top_right_y1 = h - top_right_bottom
    if w - top_right_left >= min_w and top_right_y1 >= min_h:
        variants.append(
            (
                "top_right",
                tmpl[:top_right_y1, top_right_left:],
            )
        )

    return variants


def _verify_support_ce(
    store: TemplateStore,
    img: np.ndarray,
    region: dict,
    template_path: str,
    threshold: float,
    mlb_required: bool = False,
    grand_bond_ce_mode: str | None = None,
    full_gate_threshold: float = CE_OCCLUSION_SAFE_MIN_FULL_SCORE,
    mlb_icon_threshold: float = CE_DECORATION_ICON_THRESHOLD,
    bond_icon_threshold: float = CE_DECORATION_ICON_THRESHOLD,
) -> dict:
    """Score a row's CE icon against ``template_path``.

    ``region`` is the absolute search window projected from a row anchor.
    Match grayscale artwork at the frame's icon scale, masking ordinary
    full-template corners occupied by UI decorations. Bond slots retain
    their separate inset/full artwork geometry.

    Returns ``{"score": float, "passed": bool}``. An empty crop yields
    ``score=0.0, passed=False``. An unreadable template raises
    ``TemplateLoadError``.
    """
    h, w = img.shape[:2]
    if h == 0 or w == 0:
        return {"score": 0.0, "passed": False, "error": "empty image", "iconChecks": []}

    mode = (grand_bond_ce_mode or "any").strip()
    bond_mode_active = mode in ("bond", "bondNp")

    # Bond CE thumbnails in some Grand Saber rows render the artwork at its
    # native ~2.2:1 aspect ratio centered within the wider 3.45:1 slot
    # rect; the side margins carry decorative overlays (the orb / throne
    # icon at the left, the MLB star at the right). Including those
    # margins in the artwork search drives ``cv2.matchTemplate`` against
    # large bright outliers that aren't in ``card_ce.png`` and the
    # correlation collapses (~0.05 even when the asset and the on-screen
    # thumbnail come from the same source image — see
    # ``src-tauri/assets/ces/1972/card_ce.png`` vs Iori's slot 1). For
    # bond rows we also search an inset artwork box that excludes these
    # margins. Some Grand-link rows render artwork across the whole slot,
    # so the inset must also be checked at the full-slot template scale.
    if bond_mode_active:
        inset_artwork_region = {
            "x": float(region["x"]) + float(region["w"]) * BOND_CE_ARTWORK_INSET_FRAC,
            "y": float(region["y"]),
            "w": float(region["w"]) * (1.0 - 2.0 * BOND_CE_ARTWORK_INSET_FRAC),
            "h": float(region["h"]),
        }
        artwork_regions = [
            ("inset_scaled", inset_artwork_region),
            ("full", region),
            ("inset", inset_artwork_region),
        ]
    else:
        artwork_regions = [("full", region)]

    # Resize the template to match the on-screen icon's pixel size in the
    # **full** screenshot (not the crop), since the crop is sliced at
    # native scale. Forcing both axes also corrects the small aspect-
    # ratio mismatch between the cropped template and the rendered icon.
    target_w = max(8, int(round(CE_ICON_W_FRAC * w)))
    target_h = max(8, int(round(CE_ICON_H_FRAC * h)))
    tmpl = _load_ce_template(store, template_path, target_w, target_h)

    # Relax the base artwork threshold for bond slots only; see the
    # ``BOND_CE_ARTWORK_THRESHOLD`` comment for the rationale. Take the
    # ``min`` so callers passing an *already* lower threshold (tests,
    # tuning runs) keep their tighter constraint.
    effective_base_threshold = (
        min(float(threshold), BOND_CE_ARTWORK_THRESHOLD)
        if bond_mode_active
        else float(threshold)
    )

    artwork_checks: list[dict] = []
    last_error = "empty crop"
    complete_artwork_scores: dict[str, float] = {}
    effective_full_gate_threshold = float(full_gate_threshold)
    artwork_templates = _ce_artwork_match_templates(tmpl)
    for region_kind, artwork_region in artwork_regions:
        rx = max(0, int(round(float(artwork_region["x"]) * w)))
        ry = max(0, int(round(float(artwork_region["y"]) * h)))
        rw = max(1, min(int(round(float(artwork_region["w"]) * w)), w - rx))
        rh = max(1, min(int(round(float(artwork_region["h"]) * h)), h - ry))
        crop = img[ry : ry + rh, rx : rx + rw]
        if crop.size == 0:
            continue

        crop_gray = (
            cv2.cvtColor(crop, cv2.COLOR_BGR2GRAY) if crop.ndim == 3 else crop
        )

        region_templates = artwork_templates
        if region_kind == "inset":
            # Trim the same horizontal margins from the template as from the
            # search box. Matching can still slide by the original slot's
            # extra pixels, and the artwork keeps its rendered scale.
            full_x = max(0, int(round(float(region["x"]) * w)))
            full_w = max(1, min(int(round(float(region["w"]) * w)), w - full_x))
            left = rx - full_x
            right = full_x + full_w - (rx + rw)
            end = tmpl.shape[1] - right
            if left < 0 or right < 0 or end - left < 8:
                continue
            region_templates = [("center", tmpl[:, left:end])]

        for variant, base_tmpl in region_templates:
            attempt_tmpl = base_tmpl
            attempt_threshold = effective_base_threshold

            # If the search window is too small for the icon (caller misconfigured
            # SUPPORT_CE_OFFSET_IN_ROW), shrink the template proportionally so
            # matchTemplate can still run instead of failing outright. The score
            # will be lower in that case, surfacing the bad calibration.
            if region_kind != "inset" and (
                attempt_tmpl.shape[0] > crop_gray.shape[0]
                or attempt_tmpl.shape[1] > crop_gray.shape[1]
            ):
                scale = min(
                    crop_gray.shape[0] / attempt_tmpl.shape[0],
                    crop_gray.shape[1] / attempt_tmpl.shape[1],
                )
                new_w = max(8, int(round(attempt_tmpl.shape[1] * scale)))
                new_h = max(8, int(round(attempt_tmpl.shape[0] * scale)))
                attempt_tmpl = cv2.resize(
                    attempt_tmpl, (new_w, new_h), interpolation=cv2.INTER_AREA
                )

            if (
                attempt_tmpl.shape[0] > crop_gray.shape[0]
                or attempt_tmpl.shape[1] > crop_gray.shape[1]
            ):
                last_error = "template larger than crop"
                artwork_checks.append(
                    {
                        "variant": variant,
                        "regionKind": region_kind,
                        "score": 0.0,
                        "threshold": attempt_threshold,
                        "passed": False,
                        "selected": False,
                        "error": last_error,
                    }
                )
                continue

            if variant == "full" and not bond_mode_active:
                res = cv2.matchTemplate(
                    crop_gray,
                    attempt_tmpl,
                    cv2.TM_CCOEFF_NORMED,
                    mask=_ce_full_artwork_mask(attempt_tmpl),
                )
                # A constant masked patch has no defined correlation. OpenCV
                # can return NaN/inf there; it must never become a match.
                res = np.where(np.isfinite(res), res, -1.0)
            else:
                res = cv2.matchTemplate(crop_gray, attempt_tmpl, cv2.TM_CCOEFF_NORMED)
            _, max_val, _, _ = cv2.minMaxLoc(res)
            score_candidate = float(max_val)
            if variant == "full":
                complete_artwork_scores[region_kind] = score_candidate
            artwork_checks.append(
                {
                    "variant": variant,
                    "regionKind": region_kind,
                    "score": score_candidate,
                    "threshold": attempt_threshold,
                    "passed": score_candidate >= attempt_threshold,
                    "selected": False,
                }
            )
    selected_check = None
    full_gate_score = 0.0
    full_gate_passed = False
    for check in artwork_checks:
        if "error" in check:
            continue
        is_inset = check["regionKind"] == "inset"
        # The unscaled inset is part of the full-width artwork. Other
        # partial templates use the complete artwork at their own scale.
        gate_region = "full" if is_inset else check["regionKind"]
        gate_score = complete_artwork_scores.get(gate_region, 0.0)
        gate_passed = (
            check["variant"] == "full" or gate_score >= effective_full_gate_threshold
        )
        if is_inset and not gate_passed:
            continue
        if selected_check is None or check["score"] > selected_check["score"]:
            selected_check = check
            full_gate_score = gate_score
            full_gate_passed = gate_passed

    if selected_check is None:
        return {
            "score": 0.0,
            "passed": False,
            "error": last_error,
            "iconChecks": [],
            "artworkChecks": artwork_checks,
        }

    score = selected_check["score"]
    selected_check["selected"] = True
    icon_checks: list[dict] = []
    effective_threshold = selected_check["threshold"]
    ce_passed = selected_check["passed"] and full_gate_passed

    if mlb_required:
        icon_checks.append(
            _verify_ce_decoration_icon(store,
                img,
                region,
                CE_MLB_ICON_TEMPLATE,
                "mlb",
                {"x": 0.55, "y": 0.30, "w": 0.45, "h": 0.70},
                float(mlb_icon_threshold),
            )
        )

    if mode == "bond":
        icon_checks.append(
            _verify_ce_decoration_icon(store,
                img,
                region,
                CE_GRAND_BOND_TEMPLATE,
                "grandBond",
                {"x": -0.05, "y": -0.35, "w": 0.58, "h": 1.05},
                float(bond_icon_threshold),
            )
        )
    elif mode == "bondNp":
        icon_checks.append(
            _verify_ce_decoration_icon(store,
                img,
                region,
                CE_GRAND_BOND_NP_TEMPLATE,
                "grandBondNp",
                {"x": -0.08, "y": -0.45, "w": 0.66, "h": 1.20},
                float(bond_icon_threshold),
            )
        )

    passed = ce_passed and all(check.get("passed") is True for check in icon_checks)
    return {
        "score": score,
        "passed": passed,
        "threshold": effective_threshold,
        "fullGateScore": full_gate_score,
        "fullGateThreshold": effective_full_gate_threshold,
        "fullGatePassed": full_gate_passed,
        "iconChecks": icon_checks,
        "artworkChecks": artwork_checks,
    }


def _verify_ce_decoration_icon(
    store: TemplateStore,
    img: np.ndarray,
    ce_region: dict,
    template_key: str,
    kind: str,
    rel_region: dict,
    threshold: float = CE_DECORATION_ICON_THRESHOLD,
) -> dict:
    """Match an optional CE decoration icon inside a CE-relative search box."""
    abs_region = {
        "x": float(ce_region["x"]) + float(rel_region["x"]) * float(ce_region["w"]),
        "y": float(ce_region["y"]) + float(rel_region["y"]) * float(ce_region["h"]),
        "w": float(rel_region["w"]) * float(ce_region["w"]),
        "h": float(rel_region["h"]) * float(ce_region["h"]),
    }
    abs_region = _clamp_norm_rect(abs_region)
    tmpl = store.get_template(template_key)
    match = store.score_template_region(
        img,
        tmpl,
        abs_region,
        threshold,
        template_key,
    )
    return {
        "kind": kind,
        "templateKey": template_key,
        "region": match.get("region") or abs_region,
        "score": float(match.get("score", 0.0)),
        "passed": bool(match.get("found", False)),
        "threshold": threshold,
    }


def _respond(obj: dict) -> None:
    """Write a JSON response line. Kept for tests / direct callers; the REPL
    uses :func:`_reply` so it can echo the request id."""
    print(json.dumps(obj), flush=True)


def _reply(req_id, obj: dict) -> None:
    """Write a response line, attaching the request ``id`` so the Rust client
    can ignore stale responses from previously timed-out requests."""
    if req_id is not None and "id" not in obj:
        obj = {**obj, "id": req_id}
    print(json.dumps(obj), flush=True)


def _stream_retry_allowed(req_id) -> bool:
    # Rust holds the transport lock and answers this continuation before any
    # other request can reach the REPL.
    _reply(req_id, {"retryReady": True})
    try:
        decision = json.loads(sys.stdin.readline())
    except json.JSONDecodeError:
        return False
    return isinstance(decision, dict) and decision.get("id") == req_id and decision.get("retry") is True


def _handle_find_region_command(frames: FrameSource, store: TemplateStore, cmd: dict) -> dict:
    """Handle the configurable debug/template matcher outside the REPL loop."""
    img, err = frames.load_frame(cmd)
    if img is None:
        return {"found": False, "error": err}

    use_alpha_mask = cmd.get("alphaMask") is True
    raw_tmpl = _read_template_image(
        cmd["templatePath"],
        cv2.IMREAD_UNCHANGED if use_alpha_mask else cv2.IMREAD_GRAYSCALE,
    )

    alpha_mask = None
    if use_alpha_mask and len(raw_tmpl.shape) == 3 and raw_tmpl.shape[2] == 4:
        alpha_mask = raw_tmpl[:, :, 3]
        alpha_background = cmd.get("alphaBackground")
        if isinstance(alpha_background, (int, float)):
            alpha = alpha_mask.astype(np.float32)[:, :, None] / 255.0
            background = float(np.clip(alpha_background, 0, 255))
            tmpl = cv2.cvtColor(
                (
                    raw_tmpl[:, :, :3].astype(np.float32) * alpha
                    + background * (1.0 - alpha)
                ).astype(np.uint8),
                cv2.COLOR_BGR2GRAY,
            )
            alpha_mask = None
        else:
            tmpl = cv2.cvtColor(raw_tmpl, cv2.COLOR_BGRA2GRAY)
    elif len(raw_tmpl.shape) == 3:
        tmpl = cv2.cvtColor(raw_tmpl, cv2.COLOR_BGR2GRAY)
    else:
        tmpl = raw_tmpl

    tmpl = _resize_template(tmpl, cmd.get("templateSize"))
    if alpha_mask is not None and cmd.get("templateSize"):
        alpha_mask = _resize_template(alpha_mask, cmd.get("templateSize"))
    tmpl = _crop_template(tmpl, cmd.get("templateCrop"))
    if alpha_mask is not None:
        alpha_mask = _crop_template(alpha_mask, cmd.get("templateCrop"))
    if tmpl.size == 0:
        return {"found": False, "error": "empty template crop"}

    raw_scales = cmd.get("scales")
    scales = (
        tuple(
            float(scale)
            for scale in raw_scales
            if isinstance(scale, (int, float)) and float(scale) > 0
        )
        if isinstance(raw_scales, list)
        else ()
    )
    if not scales:
        scales = (1.0,)
    matcher = (
        _match_template_region_multiscale
        if isinstance(raw_scales, list)
        else store.match_template_region
    )
    kwargs = {"scales": scales} if matcher is _match_template_region_multiscale else {}
    if matcher is _match_template_region_multiscale and alpha_mask is not None:
        kwargs["mask"] = alpha_mask
    return matcher(
        img,
        tmpl,
        cmd.get("region", DEFAULT_REGION),
        cmd.get("threshold", 0.8),
        **kwargs,
    )


@contextmanager
def _template_request(cmd: dict):
    try:
        yield
    except TemplateLoadError as exc:
        _reply(cmd.get("id"), exc.response)


def _main_repl(session: CvSession) -> None:
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            cmd = json.loads(line)
        except json.JSONDecodeError as exc:
            # No id available when the line itself failed to parse.
            _respond({"error": f"invalid JSON: {exc}"})
            continue

        with _template_request(cmd):
            req_id = cmd.get("id")
            action = cmd.get("cmd")

            if action == "quit":
                if session.frames.stream is not None:
                    try:
                        session.frames.stream.stop()
                    except Exception:  # noqa: BLE001
                        pass
                break
            elif action == "ping":
                _reply(req_id, {"ok": True, "recognitionDiagnosticsVersion": 1})
            elif action == "configure_recognition_diagnostics":
                session.diagnostics.reset(int(cmd.get("timeoutCount", 100)))
                _reply(req_id, {"ok": True})
            elif action == "get_recognition_diagnostics":
                _reply(req_id, session.diagnostics.export(session.settings.config, session.store.template_source_path_for_key))
            elif action == "load_templates":
                _reply(
                    req_id,
                    session.store.load_templates(
                        cmd["dir"],
                        bool(cmd.get("append", False)),
                        str(cmd.get("keyPrefix", "")),
                    ),
                )
            elif action == "load_config":
                _reply(req_id, session.settings.load_config(cmd["path"], bool(cmd.get("merge", False))))
            elif action == "set_server":
                _reply(req_id, session.ocr_service.set_server(str(cmd.get("server", ""))))
            elif action == "set_digit_recognition_mode":
                _reply(req_id, session.digits.set_digit_recognition_mode(str(cmd.get("mode", ""))))
            elif action == "set_sequence_recognition_mode":
                _reply(req_id, session.digits.set_sequence_recognition_mode(str(cmd.get("mode", ""))))
            elif action == "start_stream":
                _reply(req_id, session.frames.start_stream(cmd, _stream_retry_allowed))
            elif action == "scrcpy_touch":
                _reply(req_id, session.frames.scrcpy_touch(cmd))
            elif action == "stop_stream":
                _reply(req_id, session.frames.stop_stream())
            elif action == "release_ocr":
                _reply(req_id, session.ocr_service.release_ocr())
            elif action == "get_frame":
                _reply(req_id, session.frames.get_frame(cmd))
            elif action == "detect":
                img, err = session.frames.load_frame(cmd)
                metadata = None
                if img is not None and cmd.get("diagnostics"):
                    if not cmd.get("imagePath") and session.frames.stream is not None:
                        img, metadata = session.frames.stream.get_latest_snapshot()
                    else:
                        metadata = {"source": "image", "width": img.shape[1], "height": img.shape[0]}
                if img is None:
                    if cmd.get("diagnostics"):
                        session.diagnostics.no_frame(err or "frame unavailable")
                    _reply(req_id, {"screen": "Unknown", "score": 0.0, "error": err or "frame unavailable"})
                elif cmd.get("diagnostics"):
                    _reply(req_id, session.diagnostics.detect(img, metadata, partial(_detect_screen, session.settings, session.store), cmd.get("screenNames")))
                else:
                    _reply(req_id, _detect_screen(session.settings, session.store, img, cmd.get("screenNames")))
            elif action == "find_element":
                img, err = session.frames.load_frame(cmd)
                if img is None:
                    _reply(req_id, {"found": False, "error": err})
                else:
                    _reply(
                        req_id,
                        _find_element(session.store,
                            img,
                            cmd["templateKey"],
                            cmd.get("region", DEFAULT_REGION),
                            cmd.get("threshold", 0.8),
                            bool(cmd.get("requireApRecoveryEnabled", False)),
                            cmd.get("templateReferenceWidth"),
                        ),
                    )
            elif action == "find_element_by_name":
                img, err = session.frames.load_frame(cmd)
                if img is None:
                    _reply(req_id, {"found": False, "error": err})
                else:
                    _reply(
                        req_id,
                        _find_element_by_name(session.ocr_service, session.settings, session.store,
                            img,
                            cmd["screen"],
                            cmd["element"],
                        ),
                    )
            elif action == "find_rank_up_quest_rows":
                img, err = session.frames.load_frame(cmd)
                if img is None:
                    _reply(
                        req_id,
                        {
                            "rows": [],
                            "diagnostics": {
                                "rankUpAnchorCount": 0,
                                "costAnchorCount": 0,
                                "pairedRowCount": 0,
                            },
                            "error": err,
                        },
                    )
                else:
                    _reply(req_id, _find_rank_up_quest_rows(session.settings, session.store, img))
            elif action == "find_interlude_rows":
                img, err = session.frames.load_frame(cmd)
                if img is None:
                    _reply(req_id, {"error": err})
                else:
                    _reply(req_id, _find_interlude_rows(session.store, img, cmd["screen"]))
            elif action == "read_region_luma":
                img, err = session.frames.load_frame(cmd)
                if img is None:
                    _reply(
                        req_id,
                        {
                            "ok": False,
                            "meanLuma": 0.0,
                            "meanSaturation": 0.0,
                            "meanValue": 0.0,
                            "error": err,
                        },
                    )
                else:
                    _reply(req_id, _read_region_luma(img, cmd.get("region", DEFAULT_REGION)))
            elif action == "probe_order_change_selection":
                img, err = session.frames.load_frame(cmd)
                if img is None:
                    _reply(
                        req_id,
                        {
                            "ok": False,
                            "selected": False,
                            "brightCount": 0,
                            "sampleLumas": [],
                            "error": err,
                        },
                    )
                else:
                    _reply(
                        req_id,
                        _probe_order_change_selection(
                            img,
                            float(cmd["slotX"]),
                            float(cmd.get("slotY", ORDER_CHANGE_SELECTION_POINT_Y)),
                            cmd.get("server"),
                        ),
                    )
            elif action == "probe_skill_use_dialog":
                img, err = session.frames.load_frame(cmd)
                if img is None:
                    _reply(req_id, {"found": False, "score": 0.0, "meanLuma": 0.0, "error": err})
                else:
                    _reply(
                        req_id,
                        _probe_skill_use_dialog(session.store,
                            img,
                            cmd["templateKey"],
                            cmd.get("dialogRegion", DEFAULT_REGION),
                            float(cmd.get("dialogThreshold", 0.8)),
                            cmd.get("confirmRegion", DEFAULT_REGION),
                        ),
                    )
            elif action == "read_battle_scene":
                img, err = session.frames.load_frame(cmd)
                if img is None:
                    _reply(req_id, {"scene": None, "total": None, "error": err})
                else:
                    _reply(
                        req_id,
                        _read_battle_scene(session.digits, session.store,
                            img,
                            cmd.get("region", DEFAULT_REGION),
                            debug=bool(cmd.get("debug", False)),
                        ),
                    )
            elif action == "find_command_cards":
                regions = cmd.get("cardRegions") or list(DEFAULT_COMMAND_CARD_SLOTS)
                img, err = _load_command_card_frame(session.frames, cmd, regions)
                if img is None:
                    _reply(req_id, {"cards": [], "error": err})
                else:
                    _reply(
                        req_id,
                        _find_command_cards(session.store,
                            img,
                            regions,
                            [int(s) for s in cmd.get("servantIds", []) if s is not None],
                            cmd.get("assetsDir"),
                            float(cmd.get("faceThreshold", 0.5)),
                            bool(cmd.get("includeCriticalChance", True)),
                            cmd.get("commandCodes"),
                        ),
                    )
            elif action == "find_noble_phantasms":
                img, err = session.frames.load_frame(cmd)
                if img is None:
                    _reply(req_id, {"slots": [], "error": err})
                else:
                    regions = cmd.get("npRegions")
                    if not regions:
                        regions = list(DEFAULT_NP_CARD_SLOTS)
                    gauge_regions = cmd.get("npGaugeRegions")
                    _reply(
                        req_id,
                        _find_noble_phantasms(session.digits, session.store,
                            img,
                            regions,
                            gauge_regions,
                            bool(cmd.get("includeDigitModelDebug", False)),
                            bool(cmd.get("includeSequenceRecognition", False)),
                        ),
                    )
            elif action == "find_supports":
                img, err = session.frames.load_frame(cmd)
                if img is None:
                    _reply(
                        req_id,
                        {
                            "supports": [],
                            "diagnostics": {
                                "listRegion": SUPPORT_LIST_REGION,
                                "nameCandidates": [],
                                "npCandidates": [],
                                "fragmentCount": 0,
                                "fragments": [],
                                "nameOnlyFallback": False,
                                "nameOnlyReason": "",
                                "requireNpMatch": bool(cmd.get("requireNpMatch", False)),
                                **_support_diagnostics_meta(),
                            },
                            "error": err,
                        },
                    )
                else:
                    _reply(
                        req_id,
                        _find_supports(session.ocr_service, session.store,
                            img,
                            cmd.get("listRegion") or SUPPORT_LIST_REGION,
                            str(cmd.get("expectedName", "")),
                            [str(n) for n in cmd.get("expectedNpNames", []) if n],
                            float(cmd.get("nameThreshold", SUPPORT_NAME_THRESHOLD)),
                            float(cmd.get("npThreshold", SUPPORT_NP_THRESHOLD)),
                            float(cmd.get("pairDy", SUPPORT_ROW_PAIR_DY)),
                            bool(cmd.get("includeSupportDetails", False)),
                            [str(n) for n in (cmd.get("expectedNames") or []) if n],
                            [str(n) for n in (cmd.get("excludedNames") or []) if n],
                            bool(cmd.get("requireNpMatch", False)),
                            bool(cmd.get("supportFullListOcrFallback", False)),
                            False,
                            bool(cmd.get("matchAnyServant", False)),
                        ),
                    )
            elif action == "ocr_region":
                img, err = session.frames.load_frame(cmd)
                if img is None:
                    _reply(req_id, {"fragments": [], "fullText": "", "error": err})
                else:
                    _reply(req_id, _ocr_region(session.ocr_service, img, cmd.get("region", DEFAULT_REGION)))
            elif action == "read_bond_level_up":
                img, err = session.frames.load_frame(cmd)
                if img is None:
                    _reply(req_id, {"ok": False, "reason": "frame_unavailable", "error": err})
                else:
                    _reply(req_id, _read_bond_level_up(session.catalogs, session.ocr_service, session.settings, session.store, img, bool(cmd.get("debug", False))))
            elif action == "read_level_digits":
                img, err = session.frames.load_frame(cmd)
                if img is None:
                    _reply(req_id, {"found": False, "current": None, "max": None, "text": "", "error": err})
                else:
                    _reply(
                        req_id,
                        _read_level_digits(session.store,
                            img,
                            cmd.get("region", DEFAULT_REGION),
                            bool(cmd.get("debug", False)),
                            prefix=str(cmd.get("templatePrefix", LEVEL_DIGIT_TEMPLATE_PREFIX)),
                            suffix=str(cmd.get("templateSuffix", LEVEL_DIGIT_TEMPLATE_SUFFIX)),
                            bright_threshold=int(cmd.get("brightThreshold", LEVEL_DIGIT_BRIGHT_THRESHOLD)),
                            min_score=float(cmd.get("minScore", LEVEL_DIGIT_MIN_SCORE)),
                        ),
                    )
            elif action == "verify_team_slots":
                from mash_cv.team_verification import verify_team_slots
                img, err = session.frames.load_frame(cmd)
                if img is None:
                    _reply(req_id, {"error": err})
                else:
                    _reply(req_id, verify_team_slots(img, cmd.get("targets", [])))
            elif action == "recognize_owned_grand_ce":
                from mash_cv.owned_grand_ce import EMPTY_SLOT_NAMES, recognize_owned_grand_ce
                img, err = session.frames.load_frame(cmd)
                if img is None:
                    _reply(req_id, {"error": err})
                else:
                    slots = cmd.get("slots")
                    empty_templates = None
                    if slots is not None:
                        empty_templates = []
                        for name in EMPTY_SLOT_NAMES:
                            try:
                                empty_templates.append(session.store.get_template(f"team_grand_ce/{name}"))
                            except TemplateLoadError:
                                empty_templates.append(None)
                    _reply(req_id, recognize_owned_grand_ce(
                        img, slots,
                        session.store.get_template("team_grand_ce/title"),
                        session.store.get_template("shared/button_dialog"),
                        empty_templates,
                    ))
            elif action == "verify_support_ce":
                img, err = session.frames.load_frame(cmd)
                if img is None:
                    _reply(req_id, {"score": 0.0, "passed": False, "error": err})
                    continue
                template_path = cmd.get("templatePath")
                if not template_path:
                    _reply(
                        req_id,
                        {"score": 0.0, "passed": False, "error": "missing 'templatePath'"},
                    )
                    continue
                _reply(
                    req_id,
                    _verify_support_ce(session.store,
                        img,
                        cmd.get("region", DEFAULT_REGION),
                        template_path,
                        float(cmd.get("threshold", 0.7)),
                        bool(cmd.get("mlbRequired", False)),
                        cmd.get("grandBondCeMode"),
                        float(cmd.get("fullGateThreshold", CE_OCCLUSION_SAFE_MIN_FULL_SCORE)),
                        float(cmd.get("mlbIconThreshold", CE_DECORATION_ICON_THRESHOLD)),
                        float(cmd.get("bondIconThreshold", CE_DECORATION_ICON_THRESHOLD)),
                    ),
                )
            elif action == "find_region":
                _reply(req_id, _handle_find_region_command(session.frames, session.store, cmd))
            elif action in (
                "find_item_grid",
                "find_enhancement_servant_grid",
                "read_craft_essence_grid",
            ):
                deadline = time.monotonic() + float(cmd.get("retrySeconds", 0.0))
                interval = float(cmd.get("retryIntervalSeconds", 0.15))
                attempts = 0
                last_result: Optional[dict] = None
                while True:
                    img, err = session.frames.load_frame(cmd)
                    attempts += 1
                    if img is None:
                        _reply(req_id, {"found": False, "error": err})
                        break
                    if action == "find_item_grid":
                        last_result = _find_item_grid(session.store, img, cmd)
                    elif action == "read_craft_essence_grid":
                        last_result = _read_craft_essence_grid(session.ocr_service, session.store, img, cmd)
                    else:
                        last_result = _find_enhancement_servant_grid(session.store, img, cmd)
                    last_result["diagnostics"]["attempts"] = attempts
                    if last_result["diagnostics"].get("anchorCount", 0) > 0:
                        _reply(req_id, last_result)
                        break
                    if "imagePath" in cmd or time.monotonic() >= deadline:
                        _reply(req_id, last_result)
                        break
                    time.sleep(max(0.02, interval))
            elif action == "read_craft_essence_main_target":
                img, err = session.frames.load_frame(cmd)
                if img is None:
                    _reply(req_id, {"found": False, "error": err})
                    continue
                _reply(req_id, _read_craft_essence_main_target(session.ocr_service, img))
            else:
                _reply(req_id, {"error": f"unknown command: {action}"})


def main() -> None:
    configure_stdio()
    if os.environ.get("MASH_CV_PROCESS_MODE") == "ocr-worker":
        from mash_cv.ocr_worker import main as ocr_worker_main

        ocr_worker_main()
        return

    session = CvSession()
    try:
        _main_repl(session)
    finally:
        session.close()
