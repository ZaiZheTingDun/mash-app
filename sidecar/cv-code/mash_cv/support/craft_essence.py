import cv2
import numpy as np

from mash_cv.core.geometry import _clamp_norm_rect
from mash_cv.core.matching import STATIC_TEMPLATE_REFERENCE_WIDTH
from mash_cv.core.templates import (
    TemplateLoadError,
    TemplateStore,
    _read_template_image,
    ce_artwork_paths,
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
CE_MLB_MIN_ALPHA = 128
CE_MLB_BOTTOM_PAD_1080P = 3


CE_GRAND_BOND_TEMPLATE = "shared/icon_grand_bond_ce"


CE_GRAND_BOND_NP_TEMPLATE = "shared/icon_grand_bond_ce_np"
# Near-opaque pixels are less affected by the artwork behind a bond badge.
CE_BOND_CORE_MIN_ALPHA = 230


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

# The bond badge covers the upper left instead of the ordinary bonus text.
CE_BOND_ARTWORK_OCCLUSIONS = (
    {"x": 0.0, "y": 0.0, "w": 0.18, "h": 0.60},
    {"x": 0.81, "y": 0.43, "w": 0.19, "h": 0.57},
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


# Narrow, low-contrast bond artwork is sensitive to subpixel alignment.
# Allow a lower threshold only when a specific badge must also match.
# "any" uses the configured artwork threshold.
BOND_CE_ARTWORK_THRESHOLD = 0.65


def _load_ce_template(store: TemplateStore, path: str, target_w: int, target_h: int) -> np.ndarray:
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

    if target_w > 0 and target_h > 0 and (gray.shape[1] != target_w or gray.shape[0] != target_h):
        gray = cv2.resize(gray, (target_w, target_h), interpolation=cv2.INTER_AREA)

    store.ce_template_cache[key] = gray
    return gray


def _ce_full_artwork_mask(tmpl: np.ndarray, occlusions: tuple[dict, ...]) -> np.ndarray:
    """Exclude UI decorations without dropping the full-width artwork context."""
    h, w = tmpl.shape[:2]
    mask = np.full((h, w), 255, dtype=np.uint8)
    for region in occlusions:
        x0 = int(round(region["x"] * w))
        y0 = int(round(region["y"] * h))
        x1 = int(round((region["x"] + region["w"]) * w))
        y1 = int(round((region["y"] + region["h"]) * h))
        mask[y0:y1, x0:x1] = 0
    return mask


def _masked_artwork_score(crop: np.ndarray, tmpl: np.ndarray, occlusions: tuple[dict, ...]) -> float:
    scores = cv2.matchTemplate(
        crop, tmpl, cv2.TM_CCOEFF_NORMED, mask=_ce_full_artwork_mask(tmpl, occlusions),
    )
    # Constant masked patches have no defined correlation.
    return cv2.minMaxLoc(np.where(np.isfinite(scores), scores, -1.0))[1]


def _artwork_channels(gray: np.ndarray, sigma: float) -> np.ndarray:
    # Similar gradients can dominate correlation on a narrow strip.
    # Keep the original grayscale channel alongside the sharpened one so
    # matchTemplate compares both at the same location and scale.
    detail = cv2.addWeighted(gray, 3.0, cv2.GaussianBlur(gray, (0, 0), sigma), -2.0, 0)
    return cv2.merge((gray, detail))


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
    center_right = min(CE_OCCLUSION_CENTER_RIGHT_CROP_PX, max(0, w - center_left - 1))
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


def _ordinary_artwork_region(region: dict, w: int, h: int) -> dict | None:
    # Match the runner's ce_search_region only. Grand slots 1/3 and custom
    # search windows also omit the bond mode, but have different geometry.
    if (
        round(float(region["x"]) * w) != round(0.030 * w)
        or round(float(region["w"]) * w) != round(0.145 * w)
        or round(float(region["h"]) * h) != round(0.080 * h)
    ):
        return None

    # At 2560×1440 the visible strip is 315×90 at x=102, starting 3 px
    # above the icon search window. Allow for anchor rounding on each side
    # without letting a full template slide onto the surrounding frame.
    pad = 4
    return {
        "x": (102 - pad) / 2560,
        "y": float(region["y"]) - (3 + pad) / 1440,
        "w": (315 + 2 * pad) / 2560,
        "h": (90 + 2 * pad) / 1440,
    }


def _score_ce_artwork(
    img: np.ndarray,
    region: dict,
    tmpl: np.ndarray,
    threshold: float,
    bond_slot: bool,
    full_gate_threshold: float,
) -> dict:
    """Keep the partial crops and their full-artwork gate on the same portrait."""
    h, w = img.shape[:2]
    ordinary = None if bond_slot else _ordinary_artwork_region(region, w, h)
    use_full_detail = bond_slot or ordinary is not None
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
    if bond_slot:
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
        artwork_regions = [("full", ordinary or region)]

    artwork_checks: list[dict] = []
    last_error = "empty crop"
    complete_artwork_scores: dict[str, float] = {}
    effective_full_gate_threshold = float(full_gate_threshold)
    occlusions = CE_BOND_ARTWORK_OCCLUSIONS if bond_slot else CE_FULL_ARTWORK_OCCLUSIONS
    artwork_templates = _ce_artwork_match_templates(tmpl)
    # Use the same detail scale in the template and screenshot, proportional
    # to the rendered slot height even when the artwork is inset.
    sigma = tmpl.shape[0] / 10
    for region_kind, artwork_region in artwork_regions:
        rx = max(0, int(round(float(artwork_region["x"]) * w)))
        ry = max(0, int(round(float(artwork_region["y"]) * h)))
        rw = max(1, min(int(round(float(artwork_region["w"]) * w)), w - rx))
        rh = max(1, min(int(round(float(artwork_region["h"]) * h)), h - ry))
        crop = img[ry : ry + rh, rx : rx + rw]
        if crop.size == 0:
            continue

        crop_gray = cv2.cvtColor(crop, cv2.COLOR_BGR2GRAY) if crop.ndim == 3 else crop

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

            # If the search window is too small for the icon (caller misconfigured
            # SUPPORT_CE_OFFSET_IN_ROW), shrink the template proportionally so
            # matchTemplate can still run instead of failing outright. The score
            # will be lower in that case, surfacing the bad calibration.
            if region_kind != "inset" and (
                attempt_tmpl.shape[0] > crop_gray.shape[0] or attempt_tmpl.shape[1] > crop_gray.shape[1]
            ):
                scale = min(
                    crop_gray.shape[0] / attempt_tmpl.shape[0],
                    crop_gray.shape[1] / attempt_tmpl.shape[1],
                )
                new_w = max(8, int(round(attempt_tmpl.shape[1] * scale)))
                new_h = max(8, int(round(attempt_tmpl.shape[0] * scale)))
                attempt_tmpl = cv2.resize(attempt_tmpl, (new_w, new_h), interpolation=cv2.INTER_AREA)

            if attempt_tmpl.shape[0] > crop_gray.shape[0] or attempt_tmpl.shape[1] > crop_gray.shape[1]:
                last_error = "template larger than crop"
                artwork_checks.append(
                    {
                        "variant": variant,
                        "regionKind": region_kind,
                        "score": 0.0,
                        "threshold": threshold,
                        "passed": False,
                        "selected": False,
                        "error": last_error,
                    }
                )
                continue

            search = crop_gray
            if use_full_detail and variant == "full":
                search = _artwork_channels(crop_gray, sigma)
                attempt_tmpl = _artwork_channels(attempt_tmpl, sigma)
            if variant == "full" and region_kind == "full":
                score_candidate = _masked_artwork_score(search, attempt_tmpl, occlusions)
            else:
                res = cv2.matchTemplate(search, attempt_tmpl, cv2.TM_CCOEFF_NORMED)
                score_candidate = cv2.minMaxLoc(res)[1]
            if variant == "full":
                complete_artwork_scores[region_kind] = score_candidate
                # Grand outer slots and custom windows retain the grayscale
                # full match and use detail only for a partial fallback.
                if not use_full_detail and effective_full_gate_threshold <= score_candidate < threshold:
                    detail_score = _masked_artwork_score(
                        _artwork_channels(crop_gray, sigma), _artwork_channels(attempt_tmpl, sigma), occlusions,
                    )
                    complete_artwork_scores[region_kind] = (score_candidate + detail_score) / 2
            artwork_checks.append(
                {
                    "variant": variant,
                    "regionKind": region_kind,
                    "score": score_candidate,
                    "threshold": threshold,
                    "passed": score_candidate >= threshold,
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
        gate_passed = check["variant"] == "full" or gate_score >= effective_full_gate_threshold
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

    selected_check["selected"] = True
    return {
        "score": selected_check["score"],
        "passed": selected_check["passed"] and full_gate_passed,
        "threshold": selected_check["threshold"],
        "fullGateScore": full_gate_score,
        "fullGateThreshold": effective_full_gate_threshold,
        "fullGatePassed": full_gate_passed,
        "artworkChecks": artwork_checks,
    }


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
    Match artwork at the frame's icon scale, masking the UI decorations
    for the requested slot. Bond slots also search the narrower inset.

    Returns ``{"score": float, "passed": bool}``. An empty crop yields
    ``score=0.0, passed=False``. An unreadable template raises
    ``TemplateLoadError``.
    """
    h, w = img.shape[:2]
    if h == 0 or w == 0:
        return {"score": 0.0, "passed": False, "error": "empty image", "iconChecks": []}

    # Only the middle Grand slot supplies a mode. "any" uses its geometry
    # without requiring an icon or relaxing the configured artwork threshold.
    mode = (grand_bond_ce_mode or "").strip()
    bond_slot = mode in ("any", "bond", "bondNp")
    if mode in ("bond", "bondNp"):
        threshold = min(threshold, BOND_CE_ARTWORK_THRESHOLD)

    # Resize the template to match the on-screen icon's pixel size in the
    # **full** screenshot (not the crop), since the crop is sliced at
    # native scale. Forcing both axes also corrects the small aspect-
    # ratio mismatch between the cropped template and the rendered icon.
    target_w = max(8, int(round(CE_ICON_W_FRAC * w)))
    target_h = max(8, int(round(CE_ICON_H_FRAC * h)))

    def score(path: str) -> dict:
        tmpl = _load_ce_template(store, path, target_w, target_h)
        return _score_ce_artwork(img, region, tmpl, threshold, bond_slot, full_gate_threshold)

    primary, *alternates = ce_artwork_paths(template_path)
    artwork = score(primary)
    for path in alternates:
        try:
            candidate = score(path)
        except TemplateLoadError:
            continue  # An optional portrait must not invalidate the installed artwork.
        if (candidate["passed"], candidate["score"]) > (artwork["passed"], artwork["score"]):
            artwork = candidate
    if "error" in artwork:
        return artwork

    icon_checks: list[dict] = []
    if mlb_required:
        icon_checks.append(
            _verify_ce_decoration_icon(
                store,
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
            _verify_ce_decoration_icon(
                store,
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
            _verify_ce_decoration_icon(
                store,
                img,
                region,
                CE_GRAND_BOND_NP_TEMPLATE,
                "grandBondNp",
                {"x": -0.08, "y": -0.45, "w": 0.66, "h": 1.20},
                float(bond_icon_threshold),
            )
        )

    artwork["iconChecks"] = icon_checks
    artwork["passed"] = artwork["passed"] and all(check["passed"] for check in icon_checks)
    return artwork


def _mlb_edge_score(img: np.ndarray, region: dict, star: np.ndarray, alpha: np.ndarray) -> float:
    """Measure the star's internal edges separately from its overall brightness pattern."""
    h, w = img.shape[:2]
    x, y = round(region["x"] * w), round(region["y"] * h)
    tw, th = round(region["w"] * w), round(region["h"] * h)
    patch = cv2.cvtColor(img[y : y + th, x : x + tw], cv2.COLOR_BGR2GRAY)
    template = cv2.resize(star, (tw, th), interpolation=cv2.INTER_AREA)
    core = cv2.resize(alpha, (tw, th), interpolation=cv2.INTER_AREA) == 255

    def edges(gray):
        # A translucent endpoint would measure the card underneath as well.
        values = gray.astype(np.float32)
        horizontal = np.diff(values, axis=1)[core[:, 1:] & core[:, :-1]]
        vertical = np.diff(values, axis=0)[core[1:] & core[:-1]]
        return np.concatenate((horizontal, vertical))

    actual, expected = edges(patch), edges(template)
    # Normalize by total energy so faint gradients cannot score like sharp edges.
    energy = actual @ actual + expected @ expected
    return float(2 * (actual @ expected) / energy) if energy else 0.0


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
    is_mlb = template_key == CE_MLB_ICON_TEMPLATE
    if is_mlb and img.shape[0]:
        # A slightly high row anchor can cut off the bottom of the star.
        height = img.shape[0]
        abs_region["h"] += round(CE_MLB_BOTTOM_PAD_1080P * height / 1080) / height
    abs_region = _clamp_norm_rect(abs_region)
    tmpl = store.get_template(template_key)
    match = store.score_template_region(
        img,
        tmpl,
        abs_region,
        threshold,
        template_key,
        min_alpha=CE_MLB_MIN_ALPHA if is_mlb else None,
    )
    is_bond_badge = template_key in (CE_GRAND_BOND_TEMPLATE, CE_GRAND_BOND_NP_TEMPLATE)
    if is_mlb and template_key in store.template_masks and 0 < img.shape[1] < STATIC_TEMPLATE_REFERENCE_WIDTH:
        # Integer template search already covers whole pixels. Shift the star
        # and its alpha together before resizing to sample the other three
        # half-pixel alignments, keeping the same search box and alpha cutoff.
        half = 0.5 * STATIC_TEMPLATE_REFERENCE_WIDTH / img.shape[1]
        star = cv2.merge((tmpl, store.template_masks[template_key]))
        for dx, dy in ((half, 0), (0, half), (half, half)):
            shift = np.float32([[1, 0, dx], [0, 1, dy]])
            shifted, alpha = cv2.split(cv2.warpAffine(star, shift, tmpl.shape[::-1]))
            candidate = store.score_template_region(
                img, shifted, abs_region, threshold, template_key,
                min_alpha=CE_MLB_MIN_ALPHA, mask_override=alpha,
            )
            if not candidate["region"] or candidate["score"] <= match["score"]:
                continue
            # Additional alignments can also raise scores on smooth card art.
            # Only give a shifted match as much credit as its edges support.
            score = min(candidate["score"], _mlb_edge_score(img, candidate["region"], shifted, alpha))
            if score > match["score"]:
                match = {**candidate, "score": score, "found": score >= threshold}
    elif is_bond_badge and template_key in store.template_masks:
        candidates = [tmpl]
        if img.shape[1] < STATIC_TEMPLATE_REFERENCE_WIDTH:
            # A downscaled badge can straddle pixel boundaries. A 2x2 average
            # samples half a source pixel to either side of each axis.
            candidates.extend(cv2.blur(tmpl, (2, 2), anchor=(x, y)) for x in (0, 1) for y in (0, 1))
        for candidate in candidates:
            solid = store.score_template_region(
                img, candidate, abs_region, threshold, template_key, min_alpha=CE_BOND_CORE_MIN_ALPHA,
            )
            if solid["score"] > match["score"]:
                match = solid
    return {
        "kind": kind,
        "templateKey": template_key,
        "region": match.get("region") or abs_region,
        "score": float(match.get("score", 0.0)),
        "passed": bool(match.get("found", False)),
        "threshold": threshold,
    }
