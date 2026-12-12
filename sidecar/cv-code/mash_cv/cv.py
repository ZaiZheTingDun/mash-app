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
from mash_cv.core.geometry import DEFAULT_REGION, _crop_template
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
from mash_cv.support.craft_essence import (
    CE_DECORATION_ICON_THRESHOLD,
    CE_OCCLUSION_SAFE_MIN_FULL_SCORE,
    _verify_support_ce,
)
from mash_cv.support.recognition import (
    SUPPORT_LIST_REGION,
    SUPPORT_NAME_THRESHOLD,
    SUPPORT_NP_THRESHOLD,
    SUPPORT_ROW_PAIR_DY,
    _find_supports,
    _support_diagnostics_meta,
)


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
