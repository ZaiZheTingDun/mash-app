use super::*;
use crate::commands::settings::TouchControlMode;
use crate::commands::stream::check_resolution;
use serde_json::{json, Value};

fn frame() -> Value {
    json!({"ok":true,"jpegB64":"YWJj","width":1600,"height":896})
}

fn stream(replies: impl IntoIterator<Item = Value>) -> SidecarClient {
    let mut client = SidecarClient::scripted(replies);
    client.set_scripted_stream("device", 2, (1600, 896), TouchControlMode::Scrcpy);
    client
}

fn start(client: &mut SidecarClient, size: (u32, u32)) -> Result<(), String> {
    client.set_scripted_stream("device", 2, size, TouchControlMode::Scrcpy);
    check_resolution(
        size,
        client,
        |_, _| Err("diagnostic unavailable".into()),
        |client| client.stop_stream().map_err(String::from),
        |_| {},
    )
}

fn jpeg_request() -> Value {
    json!({"cmd":"get_frame","waitSeconds":0.2})
}

#[test]
fn live_view_requests_one_jpeg_per_poll_and_classifies_only_when_selected() {
    let mut client = stream([frame(), frame(), json!({"screen":"Battle","score":0.94})]);
    let first = read_stream_frame(
        &mut client,
        |c| c.can_reuse_stream(Some("device"), 2),
        false,
        |_| panic!("unexpected restart"),
    )
    .unwrap();
    assert_eq!(first.jpeg_base64, "YWJj");
    assert_eq!((first.width, first.height), (1600, 896));
    assert_eq!((first.screen, first.score), (None, None));
    assert_eq!(client.scripted_requests(), &[jpeg_request()]);
    let second = read_stream_frame(
        &mut client,
        |c| c.can_reuse_stream(Some("device"), 2),
        true,
        |_| panic!("unexpected restart"),
    )
    .unwrap();
    assert_eq!(second.screen.as_deref(), Some("Battle"));
    assert_eq!(second.score, Some(0.94));
    assert_eq!(
        client.scripted_requests(),
        &[
            jpeg_request(),
            jpeg_request(),
            json!({"cmd":"detect","diagnostics":false})
        ]
    );
}

#[test]
fn classification_failure_does_not_restart_the_live_stream() {
    let mut client = stream([frame(), json!({"error":"classifier unavailable"})]);
    let result = read_stream_frame(
        &mut client,
        |c| c.can_reuse_stream(Some("device"), 2),
        true,
        |_| panic!("unexpected restart"),
    );
    assert!(matches!(result,Err(error) if error.contains("classifier unavailable")));
    assert_eq!(client.scripted_requests().len(), 2);
    assert!(client.can_reuse_stream(Some("device"), 2));
}

#[test]
fn changed_device_display_touch_mode_or_unsupported_size_replaces_stream_before_reading() {
    for (serial, display, size, mode) in [
        ("other", 2, (1600, 896), TouchControlMode::Scrcpy),
        ("device", 1, (1600, 896), TouchControlMode::Scrcpy),
        ("device", 2, (1600, 896), TouchControlMode::Adb),
        ("device", 2, (1600, 898), TouchControlMode::Scrcpy),
    ] {
        let mut client = stream([json!({"ok":true}), frame()]);
        client.set_scripted_stream(serial, display, size, mode);
        let result = read_stream_frame(
            &mut client,
            |c| c.can_reuse_stream(Some("device"), 2),
            false,
            |client| {
                assert_eq!(client.stream_size(), None);
                start(client, (1600, 896))
            },
        )
        .unwrap();
        assert_eq!(result.jpeg_base64, "YWJj");
        assert!(client.can_reuse_stream(Some("device"), 2));
        assert_eq!(
            client.scripted_requests(),
            &[json!({"cmd":"stop_stream"}), jpeg_request()]
        );
    }
}

#[test]
fn stale_or_invalid_cached_jpeg_reconnects_once_and_only_returns_the_new_frame() {
    for failed in [
        json!({"ok":false,"error":"decoder stopped"}),
        json!({"ok":true,"jpegB64":"***"}),
    ] {
        let mut client = stream([failed, json!({"ok":true}), frame()]);
        let result = read_stream_frame(
            &mut client,
            |c| c.can_reuse_stream(Some("device"), 2),
            false,
            |client| start(client, (1600, 896)),
        )
        .unwrap();
        assert_eq!(result.jpeg_base64, "YWJj");
        assert_eq!(
            client.scripted_requests(),
            &[jpeg_request(), json!({"cmd":"stop_stream"}), jpeg_request()]
        );
    }
}

#[test]
fn replacement_stream_must_pass_resolution_check_and_allow_adjustment_after_failed_diagnostics() {
    let stop = json!({"cmd":"stop_stream"});
    let mut client = stream([
        json!({"ok":false,"error":"decoder stopped"}),
        json!({"ok":true}),
        json!({"ok":true}),
        frame(),
    ]);
    let result = read_stream_frame(
        &mut client,
        |c| c.can_reuse_stream(Some("device"), 2),
        false,
        |client| start(client, (1600, 898)),
    );
    assert!(matches!(result,Err(error) if error==crate::stream_resolution_error(1600,898)));
    assert_eq!(client.stream_size(), None);
    assert_eq!(
        client.scripted_requests(),
        &[jpeg_request(), stop.clone(), stop]
    );
    let frame = read_stream_frame(
        &mut client,
        |c| c.can_reuse_stream(Some("device"), 2),
        false,
        |client| start(client, (1600, 896)),
    )
    .unwrap();
    assert_eq!((frame.width, frame.height), (1600, 896));
    assert_eq!(client.scripted_requests().len(), 4);
}

#[test]
fn no_second_reconnect_when_the_replacement_read_fails() {
    let mut client = stream([
        json!({"ok":false,"error":"old frame"}),
        json!({"ok":true}),
        json!({"ok":false,"error":"new frame"}),
    ]);
    let result = read_stream_frame(
        &mut client,
        |c| c.can_reuse_stream(Some("device"), 2),
        false,
        |client| start(client, (1600, 896)),
    );
    assert!(matches!(result,Err(error) if error.contains("new frame")));
    assert_eq!(
        client.scripted_requests(),
        &[jpeg_request(), json!({"cmd":"stop_stream"}), jpeg_request()]
    );
}
