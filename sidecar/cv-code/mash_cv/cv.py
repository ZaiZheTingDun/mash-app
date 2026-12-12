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

import json
import os
import sys
import time
from contextlib import contextmanager
from functools import partial
from typing import Optional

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
from mash_cv.core.frames import FrameSource
from mash_cv.core.geometry import DEFAULT_REGION, _clamp_norm_rect, _crop_template
from mash_cv.core.matching import _match_template_region_multiscale, _resize_template
from mash_cv.core.sampling import _read_region_luma
from mash_cv.core.session import CvSession
from mash_cv.core.templates import TemplateLoadError, TemplateStore, _read_template_image
from mash_cv.core.text import _ocr_region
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
from mash_cv.support.recognition import (
    SUPPORT_LIST_REGION,
    SUPPORT_NAME_THRESHOLD,
    SUPPORT_NP_THRESHOLD,
    SUPPORT_ROW_PAIR_DY,
    _find_supports,
    _support_diagnostics_meta,
)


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
