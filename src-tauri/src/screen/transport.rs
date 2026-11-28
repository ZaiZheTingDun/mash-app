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
        #[cfg(dev)]
        let command = request["cmd"].as_str().unwrap_or("unknown");
        #[cfg(dev)]
        let span = crate::telemetry::sidecar_span(command);
        #[cfg(dev)]
        let collect_card_timing = collect_command_card_timing(command, &span);
        #[cfg(dev)]
        let _entered = span.enter();
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);

        let mut tagged = request.clone();
        if let Some(obj) = tagged.as_object_mut() {
            obj.insert("id".into(), serde_json::Value::from(id));
            #[cfg(dev)]
            if collect_card_timing {
                obj.insert("collectCommandCardTiming".into(), true.into());
            }
        } else {
            return Err(format!("send_recv: request must be a JSON object, got {request}").into());
        }

        let mut line = tagged.to_string();
        line.push('\n');
        self.child
            .as_mut()
            .ok_or_else(|| "sidecar process already stopped".to_string())?
            .write(line.as_bytes())
            .map_err(|e| format!("failed to write to sidecar: {e}"))?;

        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .ok_or_else(|| format!("sidecar response timeout (waiting for id={id})"))?;
            let response = self
                .line_rx
                .recv_timeout(remaining)
                .map_err(|e| format!("sidecar response timeout: {e}"))?;
            let parsed: serde_json::Value = serde_json::from_str(&response)
                .map_err(|e| format!("invalid JSON from sidecar: {e}: {response}"))?;
            match parsed.get("id").and_then(|v| v.as_u64()) {
                Some(rid) if rid == id => {
                    #[cfg(dev)]
                    if let Some(ok) = parsed["ok"].as_bool() {
                        span.record("response_ok", ok);
                    }
                    #[cfg(dev)]
                    if collect_card_timing {
                        record_command_card_timing(&span, &parsed["commandCardTiming"]);
                    }
                    return Ok(parsed);
                }
                Some(rid) => {
                    eprintln!(
                        "[mash-cv] dropping stale response id={rid} (expected {id}): {response}"
                    );
                    continue;
                }
                None => {
                    // Strict mode: a sidecar built against this Rust client
                    // must echo the id. A response without one almost certainly
                    // means the sidecar binary is from an older build -- tell
                    // the operator instead of silently corrupting CV results.
                    return Err(format!(
                        "sidecar response missing 'id' field (rebuild mash-cv sidecar): {response}"
                    )
                    .into());
                }
            }
        }
    }
}

#[cfg(dev)]
fn collect_command_card_timing(command: &str, span: &tracing::Span) -> bool {
    command == "find_command_cards"
        && !span.is_disabled()
        && span
            .metadata()
            .is_some_and(|metadata| metadata.target() == crate::telemetry::BATTLE_TARGET)
}

#[cfg(dev)]
fn record_command_card_timing(span: &tracing::Span, timing: &serde_json::Value) {
    if let Some(outcome) = timing["presentationOutcome"].as_str() {
        span.record("presentation_outcome", outcome);
    }
    for (key, attribute) in [
        ("presentationWaitMs", "presentation_wait_ms"),
        ("recognitionMs", "recognition_ms"),
        ("criticalOcrMs", "critical_ocr_ms"),
        ("faceMatchMs", "face_match_ms"),
    ] {
        if let Some(ms) = timing[key].as_f64() {
            span.record(attribute, ms);
        }
    }
    for (key, attribute) in [
        ("criticalOcrCards", "critical_ocr_cards"),
        ("faceMatchCards", "face_match_cards"),
        ("faceMatchWorkers", "face_match_workers"),
    ] {
        if let Some(count) = timing[key].as_i64() {
            span.record(attribute, count);
        }
    }
}

#[cfg(all(dev, test))]
mod tests {
    use opentelemetry::Value;
    use opentelemetry_sdk::trace::SdkTracerProvider;
    use serde_json::json;

    use super::*;
    use crate::telemetry::{self, test_support::CompletedSpans};

    #[test]
    fn card_timing_is_opt_in_and_exports_optional_fields_under_battle_recognition() {
        let completed = CompletedSpans::default();
        let provider = SdkTracerProvider::builder()
            .with_span_processor(completed.clone())
            .build();
        let command = "find_command_cards";
        tracing::subscriber::with_default(telemetry::trace_subscriber(&provider), || {
            assert!(!collect_command_card_timing(
                command,
                &telemetry::sidecar_span(command)
            ));
            tracing::info_span!(target: telemetry::SUPPORT_TARGET, "support.search").in_scope(
                || {
                    assert!(!collect_command_card_timing(
                        command,
                        &telemetry::sidecar_span(command)
                    ));
                },
            );
            tracing::info_span!(target: telemetry::BATTLE_TARGET, "battle.recognize_cards")
                .in_scope(|| {
                    assert!(!collect_command_card_timing(
                        "detect",
                        &telemetry::sidecar_span("detect")
                    ));
                    let span = telemetry::sidecar_span(command);
                    assert!(collect_command_card_timing(command, &span));
                    record_command_card_timing(
                        &span,
                        &json!({
                            "presentationOutcome": "timeout",
                            "presentationWaitMs": 1000.5,
                            "recognitionMs": 37.2,
                            "criticalOcrMs": 0.0,
                            "criticalOcrCards": 0,
                            "faceMatchMs": 20.5,
                            "faceMatchCards": 5,
                            "faceMatchWorkers": 3
                        }),
                    );
                    let retry = telemetry::sidecar_span(command);
                    record_command_card_timing(
                        &retry,
                        &json!({ "presentationOutcome": "skipped", "faceMatchWorkers": "unknown" }),
                    );
                });
        });

        let spans = completed.0.lock().unwrap();
        let recognition = spans
            .iter()
            .find(|s| s.name == "battle.recognize_cards")
            .unwrap();
        let attr = |span: &opentelemetry_sdk::trace::SpanData, name: &str| {
            span.attributes
                .iter()
                .find(|kv| kv.key.as_str() == name)
                .map(|kv| kv.value.clone())
        };
        let cards: Vec<_> = spans
            .iter()
            .filter(|s| {
                s.name == "battle.sidecar" && attr(s, "command") == Some(Value::from(command))
            })
            .collect();
        assert_eq!(cards.len(), 2);
        assert!(cards
            .iter()
            .all(|s| s.parent_span_id == recognition.span_context.span_id()));
        let (retry, first) = (cards[0], cards[1]);
        assert_eq!(
            attr(retry, "presentation_outcome"),
            Some(Value::from("skipped"))
        );
        assert_eq!(attr(retry, "presentation_wait_ms"), None);
        assert_eq!(attr(retry, "face_match_workers"), None);
        assert_eq!(
            attr(first, "presentation_outcome"),
            Some(Value::from("timeout"))
        );
        assert_eq!(
            attr(first, "presentation_wait_ms"),
            Some(Value::F64(1000.5))
        );
        assert_eq!(attr(first, "recognition_ms"), Some(Value::F64(37.2)));
        assert_eq!(attr(first, "critical_ocr_ms"), Some(Value::F64(0.0)));
        assert_eq!(attr(first, "critical_ocr_cards"), Some(Value::I64(0)));
        assert_eq!(attr(first, "face_match_ms"), Some(Value::F64(20.5)));
        assert_eq!(attr(first, "face_match_cards"), Some(Value::I64(5)));
        assert_eq!(attr(first, "face_match_workers"), Some(Value::I64(3)));
    }
}
