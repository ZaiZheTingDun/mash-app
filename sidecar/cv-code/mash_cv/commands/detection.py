from functools import partial

import cv2
import numpy as np

from mash_cv.battle.probes import _master_panel_open, _probe_skill_use_dialog
from mash_cv.core.frames import FrameSource
from mash_cv.core.geometry import DEFAULT_REGION, _crop_template
from mash_cv.core.matching import _match_template_region_multiscale, _resize_template
from mash_cv.core.sampling import _read_region_luma
from mash_cv.core.session import CvSession
from mash_cv.core.templates import TemplateLoadError, TemplateStore, _read_template_image
from mash_cv.core.text import _ocr_region
from mash_cv.detection.elements import _find_element, _find_element_by_name
from mash_cv.detection.friend_inventory import read_inventory
from mash_cv.detection.screen import _detect_screen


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
                (raw_tmpl[:, :, :3].astype(np.float32) * alpha + background * (1.0 - alpha)).astype(np.uint8),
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
        tuple(float(scale) for scale in raw_scales if isinstance(scale, (int, float)) and float(scale) > 0)
        if isinstance(raw_scales, list)
        else ()
    )
    if not scales:
        scales = (1.0,)
    matcher = (
        _match_template_region_multiscale if isinstance(raw_scales, list) else store.match_template_region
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


def detect(session: CvSession, cmd: dict) -> dict:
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
        return {"screen": "Unknown", "score": 0.0, "error": err or "frame unavailable"}
    if cmd.get("diagnostics"):
        return session.diagnostics.detect(
            img, metadata, partial(_detect_screen, session.settings, session.store), cmd.get("screenNames")
        )
    return _detect_screen(session.settings, session.store, img, cmd.get("screenNames"))


def find_element(session: CvSession, cmd: dict) -> dict:
    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {"found": False, "error": err}
    return _find_element(
        session.store,
        img,
        cmd["templateKey"],
        cmd.get("region", DEFAULT_REGION),
        cmd.get("threshold", 0.8),
        bool(cmd.get("requireApRecoveryEnabled", False)),
        cmd.get("templateReferenceWidth"),
    )


def find_element_by_name(session: CvSession, cmd: dict) -> dict:
    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {"found": False, "error": err}
    return _find_element_by_name(
        session.ocr_service, session.settings, session.store, img, cmd["screen"], cmd["element"]
    )


def read_friend_inventory(session: CvSession, cmd: dict) -> dict:
    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {"error": err}
    return read_inventory(img, session.store.get_template)


def read_region_luma(session: CvSession, cmd: dict) -> dict:
    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {"ok": False, "meanLuma": 0.0, "meanSaturation": 0.0, "meanValue": 0.0, "error": err}
    return _read_region_luma(img, cmd.get("region", DEFAULT_REGION))


def probe_skill_use_dialog(session: CvSession, cmd: dict) -> dict:
    master = cmd.get("masterSkill") is True
    stream = session.frames.stream
    metadata = None
    if master and stream is not None and not cmd.get("imagePath"):
        # Pixels and identity must refer to the same publication, even while decoding.
        img, metadata = stream.get_latest_snapshot()
        # scrcpy keeps its last frame after the decoder exits. MuMu can detect
        # a capture timeout while reading the snapshot, so check liveness here.
        if not stream.is_alive():
            return {"error": stream.stopped_error}
        err = "no frame available" if img is None else None
    else:
        img, err = session.frames.load_frame(cmd)
    if img is None:
        if master:
            return {"error": err}
        return {"found": False, "score": 0.0, "meanLuma": 0.0, "error": err}
    dialog = _probe_skill_use_dialog(
        session.store,
        img,
        cmd["templateKey"],
        cmd.get("dialogRegion", DEFAULT_REGION),
        float(cmd.get("dialogThreshold", 0.8)),
        cmd.get("confirmRegion", DEFAULT_REGION),
    )
    if not master:
        return dialog

    result = {"masterPanel": _master_panel_open(img), "dialog": dialog}
    for key, name in (
        ("menu", "battle_action_menu"),
        ("attack", "attack_button"),
        ("target", "skill_target_close_button"),
        ("orderChange", "order_change_close_button"),
    ):
        try:
            match = _find_element_by_name(session.ocr_service, session.settings, session.store, img, "Battle", name)
            result[key] = None if match.get("error") else match["found"]
        except TemplateLoadError:
            # Only the extra controls are optional.
            result[key] = None
    if metadata and metadata.get("streamId") and metadata.get("frameId") is not None:
        result.update(streamId=metadata["streamId"], frameId=metadata["frameId"])
        if result["masterPanel"] is not None:
            # A newer frame can invalidate the panel, never supply controls for this snapshot.
            newer, _ = stream.wait_for_new_snapshot(metadata["frameId"], 0)
            if newer is not None and _master_panel_open(newer) != result["masterPanel"]:
                result["masterPanel"] = None
    return result


def ocr_region(session: CvSession, cmd: dict) -> dict:
    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {"fragments": [], "fullText": "", "error": err}
    return _ocr_region(session.ocr_service, img, cmd.get("region", DEFAULT_REGION))


def find_region(session: CvSession, cmd: dict) -> dict:
    return _handle_find_region_command(session.frames, session.store, cmd)
