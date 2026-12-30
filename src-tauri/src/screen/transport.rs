//! Serialized JSON-line transport shared by recognition and input clients.

use super::CvError;
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub(super) struct SidecarTransport {
    pub child: Option<tauri_plugin_shell::process::CommandChild>,
    /// Stdout lines forwarded from the async process reader.
    pub line_rx: mpsc::Receiver<String>,
    /// Shared across recognition and input; zero is reserved for untagged requests.
    pub next_id: u64,
}

impl SidecarTransport {
    pub fn send_recv(
        &mut self,
        request: &serde_json::Value,
        timeout: Duration,
    ) -> Result<serde_json::Value, CvError> {
        self.send_recv_with_retry_gate(request, timeout, None)
    }

    pub(super) fn send_recv_with_retry_gate(
        &mut self,
        request: &serde_json::Value,
        timeout: Duration,
        is_cancelled: Option<&dyn Fn() -> bool>,
    ) -> Result<serde_json::Value, CvError> {
        #[cfg(dev)]
        let span = crate::telemetry::sidecar_span(request);
        #[cfg(dev)]
        let _entered = span.enter();
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);

        let mut tagged = request.clone();
        if let Some(obj) = tagged.as_object_mut() {
            obj.insert("id".into(), serde_json::Value::from(id));
        } else {
            return Err("send_recv: request must be a JSON object".into());
        }

        let child = self
            .child
            .as_mut()
            .ok_or_else(|| "sidecar process already stopped".to_string())?;
        let mut line = tagged.to_string();
        line.push('\n');
        child
            .write(line.as_bytes())
            .map_err(|e| format!("failed to write to sidecar: {e}"))?;

        let response = Self::receive_response(
            &self.line_rx,
            id,
            Instant::now() + timeout,
            is_cancelled,
            |decision| {
                child
                    .write(format!("{decision}\n").as_bytes())
                    .map_err(|error| format!("failed to answer scrcpy retry request: {error}"))
            },
        )?;
        #[cfg(dev)]
        if let Some(ok) = response["ok"].as_bool() {
            span.record("response_ok", ok);
        }
        Ok(response)
    }

    // Retry confirmation is part of the original request, with the same id and deadline.
    fn receive_response(
        line_rx: &mpsc::Receiver<String>,
        id: u64,
        deadline: Instant,
        mut retry_gate: Option<&dyn Fn() -> bool>,
        mut answer: impl FnMut(serde_json::Value) -> Result<(), String>,
    ) -> Result<serde_json::Value, CvError> {
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .ok_or_else(|| format!("sidecar response timeout (waiting for id={id})"))?;
            let response = line_rx
                .recv_timeout(remaining)
                .map_err(|e| format!("sidecar response timeout: {e}"))?;
            let parsed: serde_json::Value = serde_json::from_str(&response)
                .map_err(|e| format!("invalid JSON from sidecar: {e}"))?;
            match parsed.get("id").and_then(|v| v.as_u64()) {
                Some(rid) if rid == id => {
                    if parsed["retryReady"].as_bool() == Some(true) {
                        let is_cancelled =
                            retry_gate.take().ok_or("unexpected scrcpy retry request")?;
                        answer(serde_json::json!({
                            "id": id,
                            "retry": !is_cancelled(),
                        }))?;
                        continue;
                    }
                    return Ok(parsed);
                }
                Some(rid) => {
                    eprintln!("[mash-cv] dropping stale response id={rid} (expected {id})");
                    continue;
                }
                None => {
                    // Strict mode: a sidecar built against this Rust client
                    // must echo the id. A response without one almost certainly
                    // means the sidecar binary is from an older build -- tell
                    // the operator instead of silently corrupting CV results.
                    return Err(
                        "sidecar response missing 'id' field (rebuild mash-cv sidecar)".into(),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn retry_reads_live_cancellation_and_drains_the_original_request() {
        use crate::automation_control::run::AutomationRun;
        use crate::commands::automation::availability;
        use crate::device::availability::TestSource;
        use crate::device_operation::{
            AutomationKind, DeviceOperation, DeviceOperationCoordinator,
        };

        for close in [false, true] {
            let devices = DeviceOperationCoordinator::default();
            let run = AutomationRun::new(
                devices
                    .reserve(DeviceOperation::Automation(AutomationKind::Battle))
                    .unwrap(),
            );
            let control = run.control();
            run.lease().bind_device("video-device").unwrap();
            let device = TestSource::new(Some(false));
            let binding = availability::bind(device.availability(), &control);
            let check = || control.is_cancelled();
            let (tx, rx) = mpsc::channel();
            tx.send(json!({"id": 4, "retryReady": true}).to_string())
                .unwrap();
            tx.send(json!({"id": 5, "retryReady": true}).to_string())
                .unwrap();
            if close {
                devices.begin_close();
            }
            let result = SidecarTransport::receive_response(
                &rx,
                5,
                Instant::now() + Duration::from_secs(2),
                Some(&check),
                |decision| {
                    assert_eq!(device.counts(), (1, 0));
                    assert_eq!(decision, json!({"id": 5, "retry": !close}));
                    tx.send(json!({"id": 5, "ok": !close}).to_string()).unwrap();
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(result, json!({"id": 5, "ok": !close}));
            drop(binding);
            assert_eq!(device.counts(), (1, 1));
        }
    }

    #[test]
    fn expired_request_cannot_authorize_a_retry_or_consume_a_late_result() {
        let (tx, rx) = mpsc::channel();
        tx.send(json!({"id": 5, "retryReady": true}).to_string())
            .unwrap();
        let result = SidecarTransport::receive_response(
            &rx,
            5,
            Instant::now() - Duration::from_secs(1),
            Some(&|| false),
            |_| panic!("unexpected retry after deadline"),
        );
        assert!(result.unwrap_err().to_string().contains("timeout"));
        assert!(rx.try_recv().is_ok());
    }

    #[test]
    fn preview_never_confirms_and_automation_confirms_only_once() {
        for preview in [true, false] {
            let (tx, rx) = mpsc::channel();
            for _ in 0..2 {
                tx.send(json!({"id": 1, "retryReady": true}).to_string())
                    .unwrap();
            }
            let mut replies = 0;
            let result = SidecarTransport::receive_response(
                &rx,
                1,
                Instant::now() + Duration::from_secs(2),
                if preview { None } else { Some(&|| false) },
                |_| {
                    replies += 1;
                    Ok(())
                },
            );
            assert_eq!(
                result.unwrap_err().to_string(),
                "unexpected scrcpy retry request"
            );
            assert_eq!(replies, if preview { 0 } else { 1 });
        }
    }
}
