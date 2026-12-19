import ctypes as ct
from unittest.mock import Mock, call

import numpy as np
import pytest

from mash_cv.host import mumu_window


@pytest.fixture
def renderer(monkeypatch):
    user, gdi = Mock(), Mock()
    user.IsWindowVisible.return_value = user.IsChild.return_value = True
    user.IsIconic.return_value = False
    user.GetDC.return_value = 10
    gdi.CreateCompatibleDC.return_value = 11
    gdi.CreateCompatibleBitmap.return_value = 12
    gdi.SelectObject.return_value = 13

    def owner(hwnd, out):
        out._obj.value = 42

    def rect(hwnd, out):
        assert hwnd == 2
        out._obj.right, out._obj.bottom = 742, 417
        return True

    def read(dc, bitmap, start, height, ptr, header, mode):
        assert header._obj.height == -417
        ct.memmove(ptr, bytes([50, 60, 70, 0]) * (742 * 417), 742 * 417 * 4)
        return height

    user.GetWindowThreadProcessId.side_effect = owner
    user.GetClientRect.side_effect = rect
    gdi.GetDIBits.side_effect = read
    monkeypatch.setattr(mumu_window, "_libraries", lambda: (user, gdi))
    return mumu_window.WindowCapture({"pid": 42, "main": 1, "render": 2}, (1280, 720))


def test_prints_only_selected_render_child_and_scales_to_sdk(renderer):
    image = renderer.bgr()
    renderer.user.PrintWindow.assert_called_once_with(2, 11, 2)
    renderer.user.IsChild.assert_called_with(1, 2)
    assert image.shape == (720, 1280, 3)
    assert image[0, 0].tolist() == [50, 60, 70]


@pytest.mark.parametrize("reason", ["pid", "child", "minimized", "shape"])
def test_invalid_target_prevents_capture(renderer, reason):
    if reason == "pid":
        renderer.pid += 1
    elif reason == "child":
        renderer.user.IsChild.return_value = False
    elif reason == "minimized":
        renderer.user.IsIconic.return_value = True
    else:
        renderer.sdk_size = (720, 1280)
    with pytest.raises(ValueError):
        renderer.bgr()
    renderer.user.PrintWindow.assert_not_called()


def test_failed_print_restores_and_releases_gdi_resources(renderer):
    renderer.user.PrintWindow.return_value = False
    with pytest.raises(ValueError, match="截图失败"):
        renderer.bgr()
    assert renderer.gdi.SelectObject.call_args_list == [call(11, 12), call(11, 13)]
    renderer.gdi.DeleteDC.assert_called_once_with(11)
    renderer.gdi.DeleteObject.assert_called_once_with(12)
    renderer.user.ReleaseDC.assert_called_once_with(2, 10)


@pytest.mark.parametrize("failure", ["print", "read"])
@pytest.mark.parametrize("active", [False, True])
def test_transient_window_failure_retries_on_same_target(renderer, monkeypatch, capsys, failure, active):
    from mash_cv.streaming import mumu as native

    sdk = Mock()
    sdk.resolve_display.return_value = 7
    sdk.current_size.return_value = renderer.sdk_size
    sdk.bgr.return_value = np.zeros((720, 1280, 3), np.uint8)
    monkeypatch.setattr(native, "Capture", lambda *_: sdk)
    monkeypatch.setattr(native, "WindowCapture", lambda *_: renderer)
    monkeypatch.setattr(native, "_BLACK_SECONDS", 0)
    reader = native.NativeFrames(sdk, 7, dict(vmIndex=0, packageName="game", windowFallback=True))
    if active:
        reader.bgr(wait_for_image=True)
    if failure == "print":
        renderer.user.PrintWindow.side_effect = [False, True]
    else:
        read = renderer.gdi.GetDIBits.side_effect
        renderer.gdi.GetDIBits.side_effect = lambda *args: (
            0 if renderer.gdi.GetDIBits.call_count == 1 + int(active) else read(*args)
        )
    frame = reader.bgr(wait_for_image=True)
    assert frame[0, 0].tolist() == [50, 60, 70]
    assert reader.window is renderer
    assert renderer.user.ReleaseDC.call_count == 2 + int(active)
    assert capsys.readouterr().err.count("[mumu-window-warning]") == 1


def test_window_resize_discards_torn_frame_but_preserves_sdk_dimensions(renderer, monkeypatch):
    sizes = iter([(742, 417), (640, 360), (640, 360), (640, 360)])
    monkeypatch.setattr(renderer, "validate", lambda: next(sizes))
    output = []

    def paint(w, h):
        output.append((w, h))
        return np.full((h, w, 4), len(output), np.uint8)

    monkeypatch.setattr(renderer, "_paint", paint)
    frame = renderer.bgr()
    assert output == [(742, 417), (640, 360)]
    assert frame.shape == (720, 1280, 3) and frame[0, 0, 0] == 2


@pytest.mark.parametrize("paint_ok", [True, False])
def test_owner_change_during_paint_is_not_retried(renderer, paint_ok):
    def change_owner(*args):
        renderer.pid += 1
        return paint_ok

    renderer.user.PrintWindow.side_effect = change_owner
    with pytest.raises(ValueError, match="所属进程"):
        renderer.bgr()
    assert renderer.user.PrintWindow.call_count == 1
    renderer.user.ReleaseDC.assert_called_once_with(2, 10)
