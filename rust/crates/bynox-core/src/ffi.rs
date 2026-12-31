use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Mutex, OnceLock};

use crate::engine::BynoxEngine;
use crate::error::ErrorCode;
use crate::storage::{json_escape, parse_json, task_to_json};

static ENGINE: OnceLock<Mutex<BynoxEngine>> = OnceLock::new();

fn global_engine() -> &'static Mutex<BynoxEngine> {
    ENGINE.get_or_init(|| Mutex::new(BynoxEngine::new()))
}

/// Executes a JSON command against the global BynoxEngine instance.
/// Panic-safe JSON FFI contract: always returns `{"ok":true,...}` or `{"ok":false,"code":"...","message":"..."}`.
pub fn handle_command_json(command_json: &str) -> String {
    let result = catch_unwind(AssertUnwindSafe(|| dispatch(command_json)));
    match result {
        Ok(Ok(payload)) => format!("{{\"ok\":true,\"data\":{payload}}}"),
        Ok(Err(err)) => format!(
            "{{\"ok\":false,\"code\":{},\"message\":{}}}",
            json_escape(err.code.as_str()),
            json_escape(&err.message)
        ),
        Err(_) => format!(
            "{{\"ok\":false,\"code\":{},\"message\":\"internal panic caught at FFI boundary\"}}",
            json_escape(ErrorCode::Internal.as_str())
        ),
    }
}

fn dispatch(command_json: &str) -> crate::error::Result<String> {
    let cmd = parse_json(command_json)?;
    let op = cmd
        .get("op")
        .and_then(|v| v.as_str())
        .ok_or_else(|| crate::error::BynoxError::invalid_input("missing 'op' field"))?;

    let mut engine = global_engine().lock().unwrap();
    match op {
        "addTask" => {
            let url = cmd
                .get("url")
                .and_then(|v| v.as_str())
                .ok_or_else(|| crate::error::BynoxError::invalid_input("missing 'url'"))?;
            let out = cmd
                .get("outputPath")
                .and_then(|v| v.as_str())
                .unwrap_or("/storage/emulated/0/Download/file.bin");
            let title = cmd
                .get("title")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let id = engine.add_task(url, out, title)?;
            Ok(format!("{{\"id\":{id}}}"))
        }
        "togglePauseOrRetry" => {
            let id = cmd
                .get("id")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| crate::error::BynoxError::invalid_input("missing 'id'"))?;
            let status = engine.toggle_pause_or_retry(id)?;
            Ok(format!("{{\"id\":{id},\"status\":{}}}", json_escape(status.as_str())))
        }
        "updateTaskLink" => {
            let id = cmd
                .get("id")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| crate::error::BynoxError::invalid_input("missing 'id'"))?;
            let new_url = cmd
                .get("newUrl")
                .and_then(|v| v.as_str())
                .ok_or_else(|| crate::error::BynoxError::invalid_input("missing 'newUrl'"))?;
            engine.update_task_link(id, new_url)?;
            Ok(format!("{{\"id\":{id}}}"))
        }
        "updateSpeedLimit" => {
            let id = cmd
                .get("id")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| crate::error::BynoxError::invalid_input("missing 'id'"))?;
            let limit = cmd
                .get("limitBytesPerSec")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            engine.update_speed_limit(id, limit)?;
            Ok(format!("{{\"id\":{id},\"limitBytesPerSec\":{limit}}}"))
        }
        "snapshot" => {
            let snap = engine.snapshot();
            let tasks_json = snap
                .tasks
                .iter()
                .map(task_to_json)
                .collect::<Vec<_>>()
                .join(",");
            let pills_json = snap
                .filter_pills
                .iter()
                .map(|p| format!("{{\"label\":{},\"count\":{}}}", json_escape(&p.label), p.count))
                .collect::<Vec<_>>()
                .join(",");
            Ok(format!(
                "{{\"totalSpeedBytesPerSec\":{},\"activeCount\":{},\"completedCount\":{},\"filterPills\":[{pills_json}],\"tasks\":[{tasks_json}]}}",
                snap.total_speed_bytes_per_sec, snap.active_count, snap.completed_count
            ))
        }
        "exportBackup" => Ok(engine.export_backup()),
        "ping" => Ok("{\"engine\":\"bynox-core\",\"version\":\"0.1.0\"}".to_string()),
        other => Err(crate::error::BynoxError::invalid_input(format!(
            "unknown op: {other}"
        ))),
    }
}

/// C-ABI entry point for JNI / UniFFI / Flutter / desktop FFI bindings.
/// Caller must free the returned pointer with `bynox_free_string`.
#[no_mangle]
pub extern "C" fn bynox_handle_command_json(cmd_ptr: *const c_char) -> *mut c_char {
    let response = if cmd_ptr.is_null() {
        format!(
            "{{\"ok\":false,\"code\":{},\"message\":\"null command pointer\"}}",
            json_escape(ErrorCode::InvalidInput.as_str())
        )
    } else {
        let c_str = unsafe { CStr::from_ptr(cmd_ptr) };
        match c_str.to_str() {
            Ok(s) => handle_command_json(s),
            Err(_) => format!(
                "{{\"ok\":false,\"code\":{},\"message\":\"command is not valid UTF-8\"}}",
                json_escape(ErrorCode::InvalidInput.as_str())
            ),
        }
    };
    CString::new(response)
        .unwrap_or_else(|_| CString::new("{\"ok\":false,\"code\":\"INTERNAL\",\"message\":\"NUL in response\"}").unwrap())
        .into_raw()
}

/// Releases strings returned by `bynox_handle_command_json`.
#[no_mangle]
pub extern "C" fn bynox_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            let _ = CString::from_raw(ptr);
        }
    }
}
