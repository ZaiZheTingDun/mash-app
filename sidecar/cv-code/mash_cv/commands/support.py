from mash_cv.core.geometry import DEFAULT_REGION
from mash_cv.core.session import CvSession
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


def find_supports(session: CvSession, cmd: dict) -> dict:
    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {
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
        }
    return _find_supports(
        session.ocr_service,
        session.store,
        img,
        cmd.get("listRegion") or SUPPORT_LIST_REGION,
        str(cmd.get("expectedName", "")),
        [str(n) for n in cmd.get("expectedNpNames", []) if n],
        float(cmd.get("nameThreshold", SUPPORT_NAME_THRESHOLD)),
        float(cmd.get("npThreshold", SUPPORT_NP_THRESHOLD)),
        float(cmd.get("pairDy", SUPPORT_ROW_PAIR_DY)),
        bool(cmd.get("includeSupportDetails", False)),
        [str(n) for n in cmd.get("expectedNames") or [] if n],
        [str(n) for n in cmd.get("excludedNames") or [] if n],
        require_np_match=bool(cmd.get("requireNpMatch", False)),
        support_full_list_ocr_fallback=bool(cmd.get("supportFullListOcrFallback", False)),
        match_any_servant=bool(cmd.get("matchAnyServant", False)),
        support_faces=cmd.get("supportFaces"),
    )


def verify_support_ce(session: CvSession, cmd: dict) -> dict:
    img, err = session.frames.load_frame(cmd)
    if img is None:
        return {"score": 0.0, "passed": False, "error": err}
    template_path = cmd.get("templatePath")
    if not template_path:
        return {"score": 0.0, "passed": False, "error": "missing 'templatePath'"}
    return _verify_support_ce(
        session.store,
        img,
        cmd.get("region", DEFAULT_REGION),
        template_path,
        float(cmd.get("threshold", 0.7)),
        bool(cmd.get("mlbRequired", False)),
        cmd.get("grandBondCeMode"),
        float(cmd.get("fullGateThreshold", CE_OCCLUSION_SAFE_MIN_FULL_SCORE)),
        float(cmd.get("mlbIconThreshold", CE_DECORATION_ICON_THRESHOLD)),
        float(cmd.get("bondIconThreshold", CE_DECORATION_ICON_THRESHOLD)),
    )
