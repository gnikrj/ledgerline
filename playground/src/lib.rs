//! Ledgerline in the browser. No JavaScript glue library: the page writes a JSON request
//! into memory it gets from `alloc`, calls `run`, and reads the JSON reply.
//!
//! Request:  { "scenario": {...}, "policy": {...} | null, "as_of": "YYYY-MM-DD" | null }
//! Reply:    { "ok": true, "summary": {...}, "tables": {...} }  or  { "ok": false, "error": "..." }

use chrono::NaiveDate;
use ledgerline::ai::{sha256_hex, AiPolicy};
use ledgerline::engine::RunOptions;
use ledgerline::report;
use ledgerline::scenario::Scenario;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
struct Request {
    scenario: Value,
    #[serde(default)]
    policy: Option<Value>,
    #[serde(default)]
    as_of: Option<String>,
}

static mut OUT: Vec<u8> = Vec::new();

/// Reserve `len` bytes for the page to write a request into.
#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut buf: Vec<u8> = Vec::with_capacity(len);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// Release memory from `alloc`.
#[unsafe(no_mangle)]
pub extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    // SAFETY: ptr/len came from `alloc` with the same len.
    unsafe { drop(Vec::from_raw_parts(ptr, 0, len)) }
}

#[unsafe(no_mangle)]
pub extern "C" fn out_ptr() -> *const u8 {
    // SAFETY: single-threaded wasm; read only between calls.
    unsafe { (*core::ptr::addr_of!(OUT)).as_ptr() }
}

#[unsafe(no_mangle)]
pub extern "C" fn out_len() -> usize {
    unsafe { (*core::ptr::addr_of!(OUT)).len() }
}

/// Run one scenario. Returns the reply length; read it with `out_ptr`.
#[unsafe(no_mangle)]
pub extern "C" fn run(ptr: *const u8, len: usize) -> usize {
    // SAFETY: the page wrote `len` bytes at `ptr` (from `alloc`).
    let input = unsafe { std::slice::from_raw_parts(ptr, len) };
    let reply = match handle(input) {
        Ok(v) => v,
        Err(e) => json!({ "ok": false, "error": e }),
    };
    let bytes = serde_json::to_vec(&reply).unwrap_or_else(|_| b"{\"ok\":false,\"error\":\"serialize\"}".to_vec());
    unsafe {
        *core::ptr::addr_of_mut!(OUT) = bytes;
        (*core::ptr::addr_of!(OUT)).len()
    }
}

fn handle(input: &[u8]) -> Result<Value, String> {
    let req: Request = serde_json::from_slice(input).map_err(|e| format!("request: {e}"))?;
    let sc = Scenario::from_json(&req.scenario.to_string()).map_err(|e| e.to_string())?;

    let mut opts = RunOptions::with_default_policy();
    if let Some(p) = req.policy {
        let text = p.to_string();
        opts.policy = serde_json::from_str::<AiPolicy>(&text).map_err(|e| format!("policy: {e}"))?;
        opts.policy_hash = sha256_hex(text.as_bytes());
        opts.policy_source = "playground".into();
    }
    if let Some(d) = req.as_of.filter(|s| !s.is_empty()) {
        opts.as_of = Some(NaiveDate::parse_from_str(&d, "%Y-%m-%d").map_err(|_| format!("as_of: bad date {d}"))?);
    }

    let a = report::assess(&sc, &opts);
    let caught: usize = a.controls.iter().map(|c| c.caught).sum();
    let tb_end = a.run.as_of;
    let tb = a.run.ledger.trial_balance(tb_end);
    Ok(json!({
        "ok": true,
        "summary": {
            "id": sc.id, "title": sc.title, "as_of": tb_end.to_string(),
            "checks_passed": a.checks_passed(), "checks_counted": a.checks_counted(),
            "controls_total": a.controls.len(), "controls_failed": a.controls_failed(),
            "caught": caught, "tb_ties": a.tb_ties(),
            "tb_debits": tb.total_debits().to_string(), "tb_credits": tb.total_credits().to_string(),
            "entries": a.run.ledger.entries().len(),
            "dso": ledgerline::collections::dso(&a.run.ar, tb_end).map(|d| d.to_string()),
            "policy_hash": a.run.policy_hash, "policy_version": a.run.policy.policy_version,
        },
        "tables": report::tables_json(&a),
    }))
}
