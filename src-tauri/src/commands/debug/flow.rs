//! CV debug "流程测试" trace commands.
//!
//! The tracing implementation behind them is only compiled with the
//! `flow-trace` Cargo feature (enabled by the local test-build script). Normal
//! releases keep these thin stubs so the command names stay registered.
#![cfg_attr(not(any(debug_assertions, feature = "flow-trace")), allow(unused_variables))]

#[cfg(any(debug_assertions, feature = "flow-trace"))]
use std::sync::Mutex;

#[cfg(any(debug_assertions, feature = "flow-trace"))]
use tauri::State;

#[cfg(any(debug_assertions, feature = "flow-trace"))]
use crate::flow_trace::{FlowTrace, FlowTraceSnapshot};

/// Enable flow tracing for the debug "流程测试" tab and reset old steps.
#[cfg(any(debug_assertions, feature = "flow-trace"))]
#[tauri::command]
pub fn flow_trace_start(trace: State<'_, Mutex<FlowTrace>>) -> Result<(), String> {
    trace
        .lock()
        .map_err(|_| "flow trace lock poisoned".to_string())?
        .start();
    Ok(())
}

#[cfg(not(any(debug_assertions, feature = "flow-trace")))]
#[tauri::command]
pub fn flow_trace_start() -> Result<(), String> {
    Err("当前构建未启用流程追踪".into())
}

#[cfg(any(debug_assertions, feature = "flow-trace"))]
#[tauri::command]
pub fn flow_trace_stop(trace: State<'_, Mutex<FlowTrace>>) -> Result<(), String> {
    trace
        .lock()
        .map_err(|_| "flow trace lock poisoned".to_string())?
        .stop();
    Ok(())
}

#[cfg(not(any(debug_assertions, feature = "flow-trace")))]
#[tauri::command]
pub fn flow_trace_stop() -> Result<(), String> {
    Ok(())
}

#[cfg(any(debug_assertions, feature = "flow-trace"))]
#[tauri::command]
pub fn flow_trace_clear(trace: State<'_, Mutex<FlowTrace>>) -> Result<(), String> {
    trace
        .lock()
        .map_err(|_| "flow trace lock poisoned".to_string())?
        .clear();
    Ok(())
}

#[cfg(not(any(debug_assertions, feature = "flow-trace")))]
#[tauri::command]
pub fn flow_trace_clear() -> Result<(), String> {
    Ok(())
}

#[cfg(any(debug_assertions, feature = "flow-trace"))]
#[tauri::command]
pub fn flow_trace_snapshot(
    trace: State<'_, Mutex<FlowTrace>>,
) -> Result<FlowTraceSnapshot, String> {
    Ok(trace
        .lock()
        .map_err(|_| "flow trace lock poisoned".to_string())?
        .snapshot())
}

/// Write the recorded steps to `app_data_dir()/debug/flow-trace-<ms>.json` so a
/// whole run can be inspected after the fact.
#[cfg(any(debug_assertions, feature = "flow-trace"))]
#[tauri::command]
pub fn flow_trace_export(
    app: crate::ProfileApp,
    trace: State<'_, Mutex<FlowTrace>>,
) -> Result<String, String> {
    let snapshot = trace
        .lock()
        .map_err(|_| "flow trace lock poisoned".to_string())?
        .snapshot();
    if snapshot.steps.is_empty() {
        return Err("还没有记录步骤，无法导出".into());
    }
    let dir = crate::profile_data_dir(&app).join("debug");
    std::fs::create_dir_all(&dir).map_err(|err| format!("创建调试目录失败: {err}"))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|err| format!("系统时间异常: {err}"))?
        .as_millis();
    let path = dir.join(format!("flow-trace-{stamp}.json"));
    let json = serde_json::to_string_pretty(&snapshot)
        .map_err(|err| format!("序列化流程记录失败: {err}"))?;
    std::fs::write(&path, json).map_err(|err| format!("写入流程记录失败: {err}"))?;
    Ok(path.display().to_string())
}

#[cfg(not(any(debug_assertions, feature = "flow-trace")))]
#[tauri::command]
pub fn flow_trace_export() -> Result<String, String> {
    Err("当前构建未启用流程追踪".into())
}

#[cfg(not(any(debug_assertions, feature = "flow-trace")))]
#[tauri::command]
pub fn flow_trace_snapshot() -> Result<serde_json::Value, String> {
    Ok(serde_json::json!({
        "enabled": false,
        "totalMs": 0.0,
        "steps": [],
        "currentStep": null,
        "unsupported": true,
    }))
}
