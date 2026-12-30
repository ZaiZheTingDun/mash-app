import cv2
import numpy as np
import pytest

from mash_cv.support import pinned_assets, recognition
from mash_cv.support.pinned_assets import FaceScores, _group_face_scores, support_face_matches

from ..cv_helpers import _load_cn_support_templates
from ..paths import SUPPORT_FIXTURES


@pytest.mark.parametrize(
    ("target", "other", "confirm", "veto"),
    [
        (.9499, None, False, False),
        (.95, None, True, False),
        (.8999, .70, False, False),
        (.90, .70, False, False),
        (.9499, .70, False, False),
        (.95, .90, True, False),
        (.95, .9001, False, False),
        (.80, .8999, False, False),
        (.85, .90, False, True),
        (.8501, .90, False, False),
        (.90, .95, False, True),
    ],
)
def test_direct_match_and_competing_text_veto(target, other, confirm, veto):
    scores = FaceScores(target, other)
    assert scores.confirms_target is confirm
    assert scores.rejects_text_match is veto


def test_group_scores_ignore_alternate_ascensions_but_require_every_competitor():
    assert _group_face_scores([.94, .95, .90, .70, .89], [2, 2, 1]) == FaceScores(.95, .90)
    assert _group_face_scores([.94, .95, .90, .70, None], [2, 2, 1]) is None
    assert _group_face_scores([None, .90], [1, 1]) is None


def test_templates_are_local_to_one_frame(monkeypatch):
    image = cv2.imread(str(SUPPORT_FIXTURES / "cn_skill_levels_6_10_6.png"))
    anchors = [{"y": 319 / 1080}, {"y": 619 / 1080}]
    template = image[300:536, 77:313].copy()
    reads = []

    def read_image(path, flags):
        reads.append(path)
        return template

    monkeypatch.setattr(pinned_assets, "read_image", read_image)
    faces = {"expected": ["灵衣.png"], "excluded": [], "competitorSizes": []}
    result = support_face_matches(image, anchors, faces)
    assert result[anchors[0]["y"]].confirms_target
    assert not result[anchors[1]["y"]].confirms_target
    assert reads == ["灵衣.png"]
    assert not support_face_matches(image, anchors, {**faces, "competitorSizes": [0]})
    template = image[600:836, 77:313].copy()
    result = support_face_matches(image, anchors, faces)
    assert result[anchors[1]["y"]].confirms_target
    assert len(reads) == 2


@pytest.fixture
def find_rows(cv_session, monkeypatch):
    """Keep the real row geometry and exercise both OCR and portrait paths."""
    image = cv2.imread(str(SUPPORT_FIXTURES / "cn_skill_levels_6_10_6.png"))
    _load_cn_support_templates(cv_session)
    anchors = recognition._support_find_confirm_button_anchors(cv_session.store, image)
    monkeypatch.setattr(recognition, "_support_find_confirm_button_anchors", lambda *_: anchors)

    def find(labels, scores, *, name="BB", np="C.C.C.", variant=None, retry=None, require_np=True):
        class Ocr:
            def text_recognizer(self, _crops):
                return [(v, .99) for pair in labels for v in ("Lv.100/100", *pair)], None

            def __call__(self, _crop):
                assert retry is not None
                return retry, None

        per_row = {a["y"]: score for a, score in zip(anchors, scores) if score is not None}
        monkeypatch.setattr(recognition, "support_face_matches", lambda *_: per_row)
        monkeypatch.setattr(cv_session.ocr_service, "get_ocr", Ocr)
        return recognition._find_supports(
            cv_session.ocr_service, cv_session.store, image, recognition.SUPPORT_LIST_REGION,
            name, [np], .65, .65, .10, require_np_match=require_np,
            excluded_names=variant["excludedNames"] if variant else ["BB迪拜"],
            support_full_list_ocr_fallback=retry is not None,
            support_faces={"competitorSizes": [1], "variant": variant},
        )

    return find


@pytest.mark.parametrize("target, competitor", [(.90, .60), (.9499, .60), (.98, .9301)])
def test_ambiguous_faces_need_their_own_text(find_rows, target, competitor):
    scores = [FaceScores(target, competitor)] * 2
    result = find_rows([("", ""), ("BB", "C.C.C.")], scores)
    row, = result["supports"]
    assert row["tap"]["y"] > .6
    assert row["nameScore"] == row["npScore"] == 1


def test_direct_and_paired_rows_return_once_in_order(find_rows):
    result = find_rows([("", ""), ("BB", "C.C.C.")], [FaceScores(.95, .90)] * 2)
    first, second = result["supports"]
    assert first["tap"]["y"] < second["tap"]["y"]
    assert first["nameScore"] == first["npScore"] == 0
    assert second["nameScore"] == second["npScore"] == 1


def test_confirmed_portrait_keeps_partial_np_below_pair_threshold(find_rows):
    result = find_rows(
        [("哈贝特洛特", "寸光之轮等级5"), ("", "")], [FaceScores(.99, None), None],
        name="哈贝特洛特", np="为你纺织的时光之轮", require_np=False,
    )
    row, = result["supports"]
    assert not result["diagnostics"]["npCandidates"]
    assert row["npText"] == "寸光之轮等级5"
    assert 0 < row["npScore"] < .65
    assert row["npRegion"]["y"] > row["nameRegion"]["y"]


def test_competing_face_veto_applies_to_name_only_matches(find_rows):
    result = find_rows([("BB", ""), ("BB", "")], [FaceScores(.70, .98), None], require_np=False)
    row, = result["supports"]
    assert row["tap"]["y"] > .6
    assert result["diagnostics"]["nameOnlyFallback"]


@pytest.mark.parametrize("top", [175, 134])
def test_full_list_retry_does_not_restore_rejected_rows(find_rows, top):
    def label(y, text):
        return ([[180, y], [420, y], [420, y + 32], [180, y + 32]], text, .99)

    retry = [label(top, "BB"), label(228, "C.C.C."), label(475, "BB"), label(528, "C.C.C.")]
    result = find_rows(
        [("BB迪拜", ""), ("BB", "C.C.C.")], [FaceScores(.99, .75), FaceScores(.72, .99)], retry=retry,
    )
    assert len(result["diagnostics"]["nameCandidates"]) == 2
    assert not result["supports"]


@pytest.mark.parametrize("first_np", ["已然遥远的理想之城", "", "构筑希望"])
def test_perfect_mash_portrait_needs_distinct_np_on_the_same_row(find_rows, first_np):
    np_name = "构筑希望的人理之盾"
    variant = {
        "names": [], "excludedNames": [], "npNames": [np_name],
        "excludedNpNames": ["已然遥远的理想之城", "已然脆弱的梦想之城"],
    }
    result = find_rows(
        [("玛修", first_np), ("", f"宝具 {np_name} 等级5")], [FaceScores(1, None)] * 2,
        name="玛修", np=np_name, variant=variant,
    )
    row, = result["supports"]
    assert row["tap"]["y"] > .6 and np_name in row["npText"]


@pytest.mark.parametrize("score", [FaceScores(1, None), None])
def test_olga_hyphen_misread_keeps_ocr_text_and_requires_the_correct_position(find_rows, score):
    name = "Ｕ－奥尔加玛丽"
    variant = {"names": [name], "excludedNames": ["奥尔加玛丽·阿尼姆斯菲亚"]}
    result = find_rows(
        [("U奥一尔加玛丽", ""), ("U一奥尔加玛丽", "")], [score] * 2,
        name=name, np="既已过去的人理之终", variant=variant, require_np=False,
    )
    row, = result["supports"]
    assert row["tap"]["y"] > .6
    assert row["nameText"] == "U一奥尔加玛丽"
    assert row["nameMatchedName"] == name


@pytest.mark.parametrize("alias", [True, False])
@pytest.mark.parametrize("score", [FaceScores(1, None), None])
def test_olga_full_name_identifies_form_even_without_unique_np(find_rows, alias, score):
    base, alternate = "Ｕ－奥尔加玛丽", "奥尔加玛丽·阿尼姆斯菲亚"
    name, other = (alternate, base) if alias else (base, alternate)
    variant = {"names": [name], "excludedNames": [other], "npNames": [], "excludedNpNames": []}
    for wrong in [other, "奥尔加玛丽", ""]:
        result = find_rows(
            [(wrong, "既已过去的人理之终"), (name, "")], [score] * 2, name=name,
            np="既已过去的人理之终", variant=variant, require_np=False,
        )
        row, = result["supports"]
        assert row["tap"]["y"] > .6 and row["nameText"] == name


@pytest.mark.parametrize("first_name", ["奥尔加玛丽·阿尼姆斯菲亚", "Ｕ－奥尔加玛丽"])
def test_mixed_name_only_row_does_not_report_page_wide_np_miss(find_rows, first_name):
    name, np_name = "奥尔加玛丽·阿尼姆斯菲亚", "既已过去的人理之终"
    variant = {"names": [name], "excludedNames": ["Ｕ－奥尔加玛丽"], "npNames": []}
    result = find_rows(
        [(first_name, f"{np_name} 等级5"), (name, "")], [FaceScores(1, None)] * 2,
        name=name, np=np_name, variant=variant, require_np=False,
    )
    rows = result["supports"]
    assert [row["npScore"] for row in rows] == ([1, 0] if first_name == name else [0])
    assert rows[-1]["tap"]["y"] > .6 and rows[-1]["nameText"] == name
    diag = result["diagnostics"]
    assert len(diag["npCandidates"]) == 1
    assert not diag["nameOnlyFallback"]
    assert diag["nameOnlyReason"] == ""


@pytest.mark.parametrize(
    "filename, name, np_name, retry",
    [
        ("cn_append_skill_levels_1_10_10_10_10.png", "大和武尊", "绝技·八岐怒涛", False),
        ("cn_skill_levels_6_10_10.png", "尼莫", "吾将远征，鹦鹉螺的大冲角", True),
    ],
)
def test_clipped_rows_still_follow_the_text_search(cv_session, filename, name, np_name, retry):
    _load_cn_support_templates(cv_session)
    cv_session.ocr_service.set_server("CN")
    image = cv2.imread(str(SUPPORT_FIXTURES / filename))
    result = recognition._find_supports(
        cv_session.ocr_service, cv_session.store, image, recognition.SUPPORT_LIST_REGION,
        name, [np_name], .65, .65, .10, require_np_match=retry, support_full_list_ocr_fallback=retry,
        support_faces={"expected": [str(SUPPORT_FIXTURES / "face_servant_421_1.png")], "competitorSizes": []},
    )
    row, = result["supports"]
    if retry:
        assert not row.get("scoreAnchor") and row["tap"]["y"] < .35
        assert row["npMatchedName"] == np_name
    else:
        assert row["tap"]["y"] > .9
        assert result["diagnostics"]["nameOnlyFallback"]
