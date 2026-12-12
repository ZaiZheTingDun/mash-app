import os
import cv2
import pytest
from .cv_helpers import (
    _TEST_SCREENSHOTS_DIR,
)

_RAPIDOCR_AVAILABLE = True


try:
    import rapidocr  # noqa: F401
except Exception:  # noqa: BLE001
    _RAPIDOCR_AVAILABLE = False


_SUPPORT_SCREENSHOT = os.path.join(_TEST_SCREENSHOTS_DIR, "support_select.png")


@pytest.mark.skipif(
    not _RAPIDOCR_AVAILABLE,
    reason="rapidocr not installed",
)
@pytest.mark.skipif(
    not os.path.isfile(_SUPPORT_SCREENSHOT),
    reason="support_select.png fixture not available",
)
class TestFindSupports:
    """Exercise the OCR-based support-row detector against a real
    support-select capture (2560x1440) showing two visible rows
    (Altria Caster + Marlin) plus a partial third row (Altria Caster
    name only — its NP line is below the visible area).
    """

    EXPECTED_NAME_ALTRIA = "アルトリア・キャスター"
    EXPECTED_NP_ALTRIA = "きみをいだく希望の星"
    EXPECTED_NAME_MARLIN = "マーリン"
    EXPECTED_NP_MARLIN = "永久に閉ざされた理想郷"

    def _img(self):
        from mash_cv.cv import (
            SUPPORT_LIST_REGION,
            SUPPORT_NAME_THRESHOLD,
            SUPPORT_NP_THRESHOLD,
            SUPPORT_ROW_PAIR_DY,
        )
        img = cv2.imread(_SUPPORT_SCREENSHOT)
        assert img is not None, f"failed to read {_SUPPORT_SCREENSHOT}"
        return (
            img,
            SUPPORT_LIST_REGION,
            SUPPORT_NAME_THRESHOLD,
            SUPPORT_NP_THRESHOLD,
            SUPPORT_ROW_PAIR_DY,
        )

    def _call(self, cv_session, name, np_names):
        from mash_cv.cv import _find_supports

        resources = os.path.join(
            os.path.dirname(__file__),
            "..",
            "..",
            "..",
            "src-tauri",
            "resources",
            "servers",
        )
        cv_session.store.load_templates(
            os.path.join(resources, "shared", "templates"),
            key_prefix="shared",
        )
        cv_session.store.load_templates(os.path.join(resources, "jp", "templates"), append=True)
        img, region, nt, npt, dy = self._img()
        return _find_supports(cv_session.ocr_service, cv_session.store, img, region, name, list(np_names), nt, npt, dy)

    def test_altria_caster_pairs_first_row(self, cv_session):
        result = self._call(cv_session, self.EXPECTED_NAME_ALTRIA, [self.EXPECTED_NP_ALTRIA])
        # Only the topmost Altria row has both name AND NP visible — the
        # bottom row (third on screen) has its name but its NP is below
        # the viewport, so it must NOT match (proves we require the pair).
        assert len(result["supports"]) == 1
        row = result["supports"][0]
        assert row["npMatchedName"] == self.EXPECTED_NP_ALTRIA
        # The matched row sits in the top half of the list (~y=0.39).
        assert row["rowRegion"]["y"] < 0.5
        # The OCR should still surface the unmatched name candidate so the
        # debug UI can visualize the partially visible third row.
        diag = result["diagnostics"]
        assert diag["fragmentCount"] > 0
        assert len(diag["nameCandidates"]) >= 2

    def test_marlin_pairs_middle_row(self, cv_session):
        result = self._call(cv_session, self.EXPECTED_NAME_MARLIN, [self.EXPECTED_NP_MARLIN])
        assert len(result["supports"]) == 1
        row = result["supports"][0]
        # Marlin sits between the two Altria rows (~y=0.67).
        assert 0.5 < row["rowRegion"]["y"] < 0.85

    def test_cross_paired_name_and_np_yields_no_match(self, cv_session):
        # Pairing Altria's name with Marlin's NP must yield zero matches:
        # they sit on different rows, and proximity pairing should reject
        # the cross combination even though both fragments are detected.
        result = self._call(cv_session,
            self.EXPECTED_NAME_ALTRIA, [self.EXPECTED_NP_MARLIN]
        )
        assert result["supports"] == []

    def test_unknown_servant_yields_no_match(self, cv_session):
        # Confirm that fuzzy matching doesn't admit completely unrelated
        # text under our default thresholds.
        result = self._call(cv_session, "ジャンヌ・ダルク", ["紅蓮の聖女"])
        assert result["supports"] == []

    def test_empty_np_names_falls_back_to_name_only_mode(self, cv_session):
        # CN servants whose Atlas JP NP names didn't survive the JP→CN
        # translation step land here with an empty ``expectedNpNames``.
        # In that case we can't pair name + NP, so each above-threshold
        # name candidate should become its own row with empty NP fields.
        # The fixture shows three rows where Altria's name appears (top
        # full row + bottom partial row) — both name candidates must
        # surface as standalone rows even though only the top row had a
        # paired NP in the strict-pairing test above.
        result = self._call(cv_session, self.EXPECTED_NAME_ALTRIA, [])
        rows = result["supports"]
        assert len(rows) >= 1
        # Every name-only row carries the name fields from the OCR fragment
        # but empty NP fields — that's the contract downstream consumers
        # use to tell name-only rows apart from paired ones.
        for row in rows:
            assert row["nameText"]
            assert row["nameScore"] >= 0.7
            assert row["npText"] == ""
            assert row["npScore"] == 0.0
            assert row["npMatchedName"] == ""
            # Synthesized rowRegion spans the full list_region width.
            assert row["rowRegion"]["w"] >= 0.3
        # Diagnostics: name candidates populated, NP candidates stay
        # empty (the loop that fills npCandidates still runs but found
        # nothing because ``expected_np_names`` was empty).
        assert len(result["diagnostics"]["nameCandidates"]) == len(rows)
        assert result["diagnostics"]["npCandidates"] == []
        # Reason flag distinguishes the two name-only paths.
        diag = result["diagnostics"]
        assert diag["nameOnlyFallback"] is True
        assert diag["nameOnlyReason"] == "noNpExpected"

    def test_unmatched_np_falls_back_to_name_only_mode(self, cv_session):
        # The "Morgan + 业已无法抵达的理想乡" scenario: caller supplies an
        # NP name that the OCR fragments don't match closely enough
        # (because the in-game CN string differs from the mooncell
        # translation). Strict pairing produces 0 supports, but the
        # graceful fallback should still emit name-only rows so the
        # runner doesn't refresh forever — and the diagnostics must
        # advertise the degraded path so the operator can spot bad data.
        result = self._call(cv_session,
            self.EXPECTED_NAME_ALTRIA, ["完全に無関係な架空宝具"]
        )
        rows = result["supports"]
        assert len(rows) >= 1, "expected name-only fallback rows"
        for row in rows:
            assert row["nameText"]
            assert row["npText"] == ""
            assert row["npScore"] == 0.0
        diag = result["diagnostics"]
        assert diag["nameOnlyFallback"] is True
        assert diag["nameOnlyReason"] == "noNpAboveThreshold"
        # The npCandidates list is empty (nothing cleared np_threshold),
        # but the closest *fragment* should still surface in the new
        # `fragments` array so the user can see what OCR actually read.
        assert diag["npCandidates"] == []
        assert len(diag["fragments"]) > 0

    def test_no_name_match_returns_empty_without_fallback(self, cv_session):
        # Last sanity check: if the name itself doesn't match (e.g. wrong
        # servant id supplied), the fallback must NOT kick in — there's
        # nothing to fall back *to*. Returning rows here would let the
        # runner tap a stranger's row.
        result = self._call(cv_session, "完全に存在しないサーヴァント", ["何かの宝具"])
        assert result["supports"] == []
        diag = result["diagnostics"]
        assert diag["nameOnlyFallback"] is False
        assert diag["nameOnlyReason"] == ""

    def test_diagnostics_fragments_carries_subthreshold_text(self, cv_session):
        # The whole point of the new `fragments` array is to surface
        # OCR text that DIDN'T clear the fuzzy threshold — typically the
        # only feedback path for diagnosing a 0-row CN run. Pass a
        # deliberately wrong NP and confirm at least one fragment shows
        # a non-zero best-NP score (proving we're scoring every fragment,
        # not just the ones above threshold).
        result = self._call(cv_session,
            self.EXPECTED_NAME_ALTRIA, ["完全に無関係な架空宝具"]
        )
        diag = result["diagnostics"]
        assert "fragments" in diag
        frags = diag["fragments"]
        assert len(frags) == diag["fragmentCount"]
        # Every fragment exposes the four diagnostic fields the debug UI
        # consumes so a missing field would silently render as NaN.
        for f in frags:
            assert "text" in f
            assert "region" in f
            assert "ocrConfidence" in f
            assert "nameScore" in f
            assert "bestNpScore" in f
            assert "bestNpName" in f
            # Fields are floats, not None — protocol guarantees defaults.
            assert isinstance(f["nameScore"], float)
            assert isinstance(f["bestNpScore"], float)
            assert 0.0 <= f["nameScore"] <= 1.0
            assert 0.0 <= f["bestNpScore"] <= 1.0
        # At least one fragment should match the expected NAME (the OCR
        # found "アルトリア" somewhere); that fragment should score >= 0.5
        # but the bestNpScore for the made-up NP must stay sub-threshold
        # everywhere — otherwise our fixture or threshold drifted.
        max_name = max(f["nameScore"] for f in frags)
        max_np = max(f["bestNpScore"] for f in frags)
        assert max_name >= 0.5, f"expected to find Altria's name; max name score = {max_name}"
        assert max_np < 0.65, f"made-up NP unexpectedly matched; max np score = {max_np}"

    def test_diagnostics_fragments_empty_np_list_keeps_zero_np_scores(self, cv_session):
        # When the caller passes no expected NPs, every fragment's
        # ``bestNpScore`` / ``bestNpName`` should be 0.0 / "" — there's
        # nothing to score against, but the array shape must stay stable
        # so frontend renderers don't have to special-case the field.
        result = self._call(cv_session, self.EXPECTED_NAME_ALTRIA, [])
        for f in result["diagnostics"]["fragments"]:
            assert f["bestNpScore"] == 0.0
            assert f["bestNpName"] == ""
