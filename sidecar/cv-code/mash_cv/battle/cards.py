import os
import sys
from concurrent.futures import ThreadPoolExecutor
from typing import Optional

import cv2
import numpy as np

from mash_cv.battle.command_codes import match_command_codes
from mash_cv.battle.critical import COMMAND_CARD_CRIT_DIGIT_REGIONS, _read_crit_digits
from mash_cv.battle.faces import (
    COMMAND_CARD_Y_WOBBLE_SCREEN,
    _command_card_face_region_bbox,
    _identify_servant_in_slot,
)
from mash_cv.core.geometry import (
    _norm_rect_from_pixels,
    _relative_region_bbox,
    _slot_to_pixels,
)
from mash_cv.core.matching import COMMAND_CARD_STATUS_TEMPLATE_SCALES
from mash_cv.core.templates import (
    TemplateLoadError,
    TemplateStore,
    _read_template_image,
)

# ---------------------------------------------------------------------------
# Command-card layout
# ---------------------------------------------------------------------------
# The five attack-screen card slots live at fixed positions on the device
# (calibrated against 2560x1440 BlueStacks captures via the `region` tool).
# Detection is therefore a per-slot lookup rather than an icon NMS sweep:
# for every slot we (a) pick the suit whose icon template scores highest
# inside the slot, and (b) match candidate servant faces inside the slot's
# upper portion.
#
# Override at runtime by passing ``cardRegions`` in the ``find_command_cards``
# command if a future device reports different coordinates.
DEFAULT_COMMAND_CARD_SLOTS: tuple[dict, ...] = (
    {"x": 0.0, "y": 0.46, "w": 0.2, "h": 0.4},
    {"x": 0.2, "y": 0.46, "w": 0.2, "h": 0.4},
    {"x": 0.4, "y": 0.46, "w": 0.2, "h": 0.4},
    {"x": 0.6, "y": 0.46, "w": 0.2, "h": 0.4},
    {"x": 0.8, "y": 0.46, "w": 0.2, "h": 0.4},
)


# Suits we consider for each slot. Ordering only matters as a deterministic
# tie-breaker if two suits score identically (extremely unlikely).
COMMAND_CARD_SUITS = ("a", "b", "q")


COMMAND_CARD_SUBREGION_X_OFFSETS: tuple[float, ...] = (0.0, 0.0, 0.0, 0.001, 0.005)


COMMAND_CARD_SUPPORT_ICON_TEMPLATE = "battle/icon_support"


COMMAND_CARD_SUPPORT_ICON_THRESHOLD = 0.70
COMMAND_CARD_SUPPORT_ICON_REFERENCE_SIZE = (1920, 1080)


COMMAND_CARD_SUPPORT_ICON_SIZE = (50, 36)


# Calibrated from the user-provided second-slot ROI:
# x=0.35, y=0.560, w=0.035, h=0.058 on a screen where slot 2 is
# x=0.2, y=0.46, w=0.2, h=0.4. Other slots only shift horizontally with
# the fixed slot pitch, while vertical wobble still follows the card.
COMMAND_CARD_SUPPORT_ICON_REGION = {
    "x": 0.75,
    "y": 0.25,
    "w": 0.175,
    "h": 0.145,
}


COMMAND_CARD_STUN_TEMPLATE_KEYS = (
    # Command-card seal varies with the card suit; sleep and stun use their
    # own icons. The templates are shared by the JP and CN clients.
    "shared/battle/command_seal_a",
    "shared/battle/command_seal_b",
    "shared/battle/command_seal_q",
    "shared/battle/command_sleep",
    "shared/battle/command_stun",
)


COMMAND_CARD_STUN_THRESHOLD = 0.70
COMMAND_CARD_STUN_REGION = {
    "x": 0.0,
    "y": 0.465,
    "w": 248.0 / 512.0,
    "h": 188.0 / 576.0,
}


COMMAND_CARD_SUIT_REGION = {"x": 0.211, "y": 0.59, "w": 0.578, "h": 0.306}


def _ensure_icon_color_sigs(store: TemplateStore, templates_dir_hint: Optional[str] = None) -> None:
    """Populate :data:`_icon_color_sig` from the RGBA suit-icon templates.

    ``TemplateStore.load_templates`` stores grayscale images and separate masks,
    both of which are needed here. We re-read the original PNGs with
    ``IMREAD_UNCHANGED`` once and remember the mean BGR of every opaque
    pixel for each suit.
    """
    if all(suit in store.icon_color_sig for suit in COMMAND_CARD_SUITS):
        return

    candidate_dirs: list[str] = []
    if templates_dir_hint and os.path.isdir(templates_dir_hint):
        candidate_dirs.append(templates_dir_hint)
    candidate_dirs.extend(
        directory
        for directory in reversed(store.template_dirs)
        if directory not in candidate_dirs and os.path.isdir(directory)
    )
    candidate_dirs.extend(
        os.path.join(directory, "battle")
        for directory in list(candidate_dirs)
        if os.path.isdir(os.path.join(directory, "battle"))
    )

    for suit in COMMAND_CARD_SUITS:
        if suit in store.icon_color_sig:
            continue
        path = None
        for d in candidate_dirs:
            cand = os.path.join(d, f"command_icon_{suit}.png")
            if os.path.isfile(cand):
                path = cand
                break
        if path is None:
            raise TemplateLoadError(f"shared/battle/command_icon_{suit}")
        raw = _read_template_image(path, cv2.IMREAD_UNCHANGED)
        if raw.ndim == 3 and raw.shape[2] == 4:
            bgr = raw[:, :, :3]
            opaque = raw[:, :, 3] > 128
        elif raw.ndim == 3:
            bgr = raw
            opaque = np.ones(raw.shape[:2], dtype=bool)
        else:
            # Single-channel template — degenerate, skip color sig.
            continue
        if not opaque.any():
            continue
        store.icon_color_sig[suit] = bgr[opaque].mean(axis=0).astype(np.float32)


def _suit_sample_bbox(
    slot_px: tuple[int, int, int, int],
    img_w: int,
    img_h: int,
    offset_x_screen: float = 0.0,
) -> tuple[int, int, int, int]:
    """Crop the slot bbox down to the calibrated suit-color sample."""
    return _relative_region_bbox(
        slot_px,
        COMMAND_CARD_SUIT_REGION,
        img_w=img_w,
        img_h=img_h,
        pad_y_screen=COMMAND_CARD_Y_WOBBLE_SCREEN,
        offset_x_screen=offset_x_screen,
    )


def _classify_suit_in_slot(
    store: TemplateStore,
    bgr_img: np.ndarray,
    slot_px: tuple[int, int, int, int],
    offset_x_screen: float = 0.0,
) -> Optional[tuple[str, float, tuple[int, int, int, int]]]:
    """Identify the suit by color signature.

    The three icon templates share the same X-shape — masked grayscale
    template matching scores them nearly identically and finds the X at
    noisy positions. Instead we compute a saturation-weighted mean BGR
    over the lower portion of the slot (where the colored suit ribbon +
    icon dominate, away from the muted face circle) and return the suit
    whose pre-computed template-color signature has the highest cosine
    similarity to that mean.

    Returns ``(suit, score, sample_bbox)`` or ``None`` if no signatures
    were loaded or the sample area is empty / colorless.
    """
    if not store.icon_color_sig:
        return None

    sample_bbox = _suit_sample_bbox(
        slot_px,
        bgr_img.shape[1],
        bgr_img.shape[0],
        offset_x_screen,
    )
    sx, by, sw, bh = sample_bbox
    roi = bgr_img[by : by + bh, sx : sx + sw]
    if roi.size == 0:
        return None

    # Saturation-weighted mean BGR: saturated pixels (the icon + ribbon)
    # dominate the average, while the muted face circle is down-weighted.
    hsv = cv2.cvtColor(roi, cv2.COLOR_BGR2HSV)
    sat = hsv[:, :, 1].astype(np.float32)
    total = float(sat.sum())
    if total <= 0.0:
        return None

    weights = (sat / total).reshape(-1)
    bgr_flat = roi.astype(np.float32).reshape(-1, 3)
    weighted_mean = (bgr_flat * weights[:, None]).sum(axis=0)
    norm_w = float(np.linalg.norm(weighted_mean))
    if norm_w < 1e-6:
        return None

    best: Optional[tuple[str, float]] = None
    for suit in COMMAND_CARD_SUITS:
        sig = store.icon_color_sig.get(suit)
        if sig is None:
            continue
        denom = norm_w * float(np.linalg.norm(sig)) + 1e-9
        score = float(np.dot(weighted_mean, sig) / denom)
        if best is None or score > best[1]:
            best = (suit, score)

    if best is None:
        return None
    return best[0], best[1], sample_bbox


def _command_card_support_icon_region_bbox(
    slot_px: tuple[int, int, int, int],
    img_w: int,
    img_h: int,
) -> tuple[int, int, int, int]:
    """Return the calibrated support-badge search region for one card slot."""
    return _relative_region_bbox(
        slot_px,
        COMMAND_CARD_SUPPORT_ICON_REGION,
        img_w=img_w,
        img_h=img_h,
        pad_y_screen=COMMAND_CARD_Y_WOBBLE_SCREEN,
    )


def _command_card_stun_region_bbox(
    slot_px: tuple[int, int, int, int],
    img_w: int,
    img_h: int,
    offset_x_screen: float = 0.0,
) -> tuple[int, int, int, int]:
    """Return the card-local region containing the unable-to-act marker."""
    return _relative_region_bbox(
        slot_px,
        COMMAND_CARD_STUN_REGION,
        img_w=img_w,
        img_h=img_h,
        pad_y_screen=COMMAND_CARD_Y_WOBBLE_SCREEN,
        offset_x_screen=offset_x_screen,
    )


def _command_card_is_stunned(
    store: TemplateStore,
    img: np.ndarray,
    region: dict,
) -> bool:
    """Whether any shared unable-to-act marker appears in ``region``."""
    for template_key in COMMAND_CARD_STUN_TEMPLATE_KEYS:
        tmpl = store.get_template(template_key)
        if store.score_template_region(
            img,
            tmpl,
            region,
            COMMAND_CARD_STUN_THRESHOLD,
            template_key=template_key,
            template_scale=COMMAND_CARD_STATUS_TEMPLATE_SCALES.get(template_key, 1.0),
        ).get("found", False):
            return True
    return False


def _resize_command_card_support_template(
    tmpl: np.ndarray,
    img: np.ndarray,
) -> np.ndarray:
    """Resize the cropped badge template to its rendered command-card size."""
    frame_h, frame_w = img.shape[:2]
    reference_w, reference_h = COMMAND_CARD_SUPPORT_ICON_REFERENCE_SIZE
    target_w, target_h = COMMAND_CARD_SUPPORT_ICON_SIZE
    scaled_w = max(1, int(round(target_w * frame_w / reference_w)))
    scaled_h = max(1, int(round(target_h * frame_h / reference_h)))
    if tmpl.shape[:2] == (scaled_h, scaled_w):
        return tmpl
    interpolation = (
        cv2.INTER_AREA if scaled_w < tmpl.shape[1] or scaled_h < tmpl.shape[0] else cv2.INTER_CUBIC
    )
    return cv2.resize(tmpl, (scaled_w, scaled_h), interpolation=interpolation)


def _find_command_cards(
    store: TemplateStore,
    img: np.ndarray,
    card_regions: list[dict],
    servant_ids: list[int],
    assets_dir: Optional[str],
    face_threshold: float = 0.5,
    include_critical_chance: bool = True,
    command_codes: Optional[dict] = None,
) -> dict:
    """Identify the suit and (optionally) servant occupying each fixed
    command-card slot.

    For every slot in ``card_regions`` we:

    1. Sample the lower portion of the slot in BGR and pick the suit
       whose template-color signature has the highest cosine similarity
       to the saturation-weighted slot color.
    2. Crop the upper portion of the slot and template-match every
       candidate face PNG (``card_servant_*.png``) under
       ``{assets_dir}/{servant_id}/`` to identify the servant.

    Returns one record per slot regardless of match quality so callers can
    visualize empty slots / debug low scores. ``servantId`` is only set
    when a face match cleared ``face_threshold`` and assets were provided.
    """
    h, w = img.shape[:2]
    if h == 0 or w == 0 or not card_regions:
        return {"cards": []}
    gray = cv2.cvtColor(img, cv2.COLOR_BGR2GRAY)

    _ensure_icon_color_sigs(store, store.templates_dir)

    can_identify = bool(servant_ids) and bool(assets_dir) and os.path.isdir(assets_dir)

    cards: list[dict] = []
    pending_faces: list[tuple[dict, tuple[int, int, int, int]]] = []
    for slot, region in enumerate(card_regions):
        slot_px = _slot_to_pixels(region, w, h)
        sx, sy, sw, sh = slot_px
        subregion_x_offset = (
            COMMAND_CARD_SUBREGION_X_OFFSETS[slot] if slot < len(COMMAND_CARD_SUBREGION_X_OFFSETS) else 0.0
        )

        record: dict = {
            "slot": slot,
            # Tap point: slot center.
            "x": (sx + sw / 2.0) / w,
            "y": (sy + sh / 2.0) / h,
            "cardRegion": {
                "x": sx / w,
                "y": sy / h,
                "w": sw / w,
                "h": sh / h,
            },
        }

        stun_region = _norm_rect_from_pixels(
            _command_card_stun_region_bbox(slot_px, w, h, subregion_x_offset),
            w,
            h,
        )
        record["isStunned"] = _command_card_is_stunned(store, img, stun_region)

        suit_match = _classify_suit_in_slot(store, img, slot_px, subregion_x_offset)
        if suit_match is not None:
            suit, sscore, sample_bbox = suit_match
            bx, by, bw, bh = sample_bbox
            record["suit"] = suit
            # Field name kept for backwards compatibility with the Rust
            # struct + frontend overlay; semantically this is now a color
            # cosine similarity in [-1, 1] (always positive in practice).
            record["iconScore"] = sscore
            record["iconRegion"] = {
                "x": bx / w,
                "y": by / h,
                "w": bw / w,
                "h": bh / h,
            }

        face_bbox = _command_card_face_region_bbox(slot_px, w, h, subregion_x_offset)
        record["faceRegion"] = _norm_rect_from_pixels(face_bbox, w, h)

        if include_critical_chance:
            crit_digit_regions = [
                _norm_rect_from_pixels(
                    _relative_region_bbox(
                        slot_px,
                        digit_rel,
                        img_w=w,
                        img_h=h,
                        pad_y_screen=COMMAND_CARD_Y_WOBBLE_SCREEN,
                        offset_x_screen=subregion_x_offset,
                    ),
                    w,
                    h,
                )
                for digit_rel in COMMAND_CARD_CRIT_DIGIT_REGIONS
            ]
            record["critDigitRegions"] = crit_digit_regions
            crit_value, crit_reads = _read_crit_digits(store, img, crit_digit_regions)
            record["critDigitReads"] = crit_reads
            if crit_value is not None:
                record["critChance"] = int(crit_value)

        support_tmpl = store.get_template(COMMAND_CARD_SUPPORT_ICON_TEMPLATE)
        if support_tmpl is not None:
            support_tmpl = _resize_command_card_support_template(support_tmpl, img)
            support_region = _norm_rect_from_pixels(
                _command_card_support_icon_region_bbox(slot_px, w, h), w, h
            )
            support_match = store.score_template_region(
                img,
                support_tmpl,
                support_region,
                COMMAND_CARD_SUPPORT_ICON_THRESHOLD,
            )
            record["isSupport"] = bool(support_match.get("found", False))
            record["supportIconScore"] = float(support_match.get("score", 0.0))
            if support_match.get("region") is not None:
                record["supportIconRegion"] = support_match["region"]
            else:
                record["supportIconRegion"] = support_region
        else:
            record["isSupport"] = False

        # Unable-to-act markers cover the portrait, and their final positional
        # fallback only needs the slot coordinates. Do not let an unreliable
        # face match block the runner's owner-detection retry loop.
        if can_identify and not record["isStunned"]:
            pending_faces.append((record, slot_px))
        cards.append(record)

    def match_slot(slot_px):
        return _identify_servant_in_slot(store, gray, slot_px, servant_ids, assets_dir, face_threshold)

    worker_count = min(3, len(pending_faces), os.cpu_count() or 1)
    slots = [slot_px for _, slot_px in pending_faces]
    if worker_count > 1:
        with ThreadPoolExecutor(max_workers=worker_count) as executor:
            matches = list(executor.map(match_slot, slots))
    else:
        matches = [match_slot(slot_px) for slot_px in slots]
    for (record, _), ident in zip(pending_faces, matches):
        if ident is not None:
            record["servantId"] = ident["servantId"]
            record["ascension"] = ident["ascension"]
            record["faceScore"] = ident["faceScore"]

    response = {"cards": cards}
    if command_codes is not None:
        try:
            matches, loaded_ids = match_command_codes(
                img,
                card_regions,
                command_codes,
                support_slots=frozenset(card["slot"] for card in cards if card["isSupport"]),
            )
        except (cv2.error, OSError, ValueError) as error:
            response["commandCodeError"] = str(error)
            print(f"[mash-cv] command code recognition failed: {error}", file=sys.stderr)
            return response
        response["loadedCommandCodeIds"] = loaded_ids
        for card, match in zip(cards, matches):
            if match is not None:
                card["commandCode"] = match
    return response
