use super::*;

// --- input coordinate sizing --------------------------------------

#[test]
fn stream_resolution_accepts_only_fixed_low_sizes_and_existing_high_sizes_in_either_orientation() {
    for (w, h) in [
        (1280, 720),
        (1600, 896),
        (1600, 900),
        (1600, 904),
        (1920, 1080),
        (1920, 1200),
        (2400, 1080),
        (2560, 1440),
    ] {
        assert!(is_supported_stream_resolution(w, h), "{w}x{h}");
        assert!(is_supported_stream_resolution(h, w), "{h}x{w}");
    }
    for (w, h) in [
        (0, 0),
        (960, 540),
        (1279, 720),
        (1280, 716),
        (1280, 724),
        (1281, 720),
        (1360, 768),
        (1366, 768),
        (1536, 864),
        (1599, 900),
        (1600, 895),
        (1600, 898),
        (1600, 902),
        (1600, 905),
        (1720, 968),
        (1792, 1008),
        (1919, 1080),
        (1920, 864),
        (1920, 1076),
        (u32::MAX, 720),
    ] {
        assert!(!is_supported_stream_resolution(w, h), "{w}x{h}");
        assert!(!is_supported_stream_resolution(h, w), "{h}x{w}");
    }
}

#[test]
fn stream_resolution_error_identifies_the_actual_problem() {
    for (width, height, cause) in [
        (720, 1279, "低于最低支持尺寸 1280×720"),
        (960, 540, "低于最低支持尺寸 1280×720"),
        (1366, 768, "暂不支持该尺寸"),
        (1536, 864, "暂不支持该尺寸"),
        (1600, 898, "暂不支持该尺寸"),
    ] {
        let reason = stream_resolution_error(width, height);
        assert!(
            reason.contains(&format!("{width}×{height}，{cause}")),
            "{reason}"
        );
        for setting in [
            "1280×720、1600×900 或至少 1920×1080 后重试",
            "900p 编码后的 1600×896 和 1600×904 也受支持",
        ] {
            assert!(reason.contains(setting), "{reason}");
        }
    }
}
