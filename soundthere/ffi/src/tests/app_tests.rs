//! SoundCraft's own: a session starts with a project, and the demo project has tracks.

use super::*;

#[test]
fn a_new_session_describes_its_project() {
    let s = loki_session_new();
    let r = call(s, "session.inspect", None);
    assert_eq!(r["ok"], true, "{r}");
    assert!(r["result"].is_object(), "{r}");
    assert_eq!(call(s, "loki.surface", None)["result"]["kind"], "timeline");
    unsafe { loki_session_free(s) };
}

#[test]
fn the_demo_project_has_tracks() {
    let s = loki_session_new();
    assert_eq!(call(s, "loki.demo", None)["ok"], true);
    let r = call(s, "session.inspect", None)["result"].clone();
    assert!(r["tracks"].as_array().is_some_and(|t| !t.is_empty()), "{r}");
    unsafe { loki_session_free(s) };
}

fn run(s: *mut LokiSession, command: &str, params: serde_json::Value) -> serde_json::Value {
    let p = serde_json::json!({"command": command, "params": params}).to_string();
    call(s, "engine.execute", Some(&p))
}

fn transport(s: *mut LokiSession) -> serde_json::Value {
    let r = call(s, "loki.transport", None);
    assert_eq!(r["ok"], true, "{r}");
    r["result"].clone()
}

fn wait() {
    std::thread::sleep(std::time::Duration::from_millis(300));
}

/// The engine plays: Play moves the playhead with no further command, `session.inspect` shows it
/// where the player is, and Stop holds it. Without an audio device (CI) the player runs a silent
/// clock, which moves the playhead the same way and says it is silent.
#[test]
fn play_moves_the_playhead_and_stop_holds_it() {
    let s = loki_session_new();
    assert_eq!(call(s, "loki.demo", None)["ok"], true);
    assert_eq!(transport(s)["device"], serde_json::Value::Null, "no output opens before Play");
    assert_eq!(run(s, "transport.toggle", serde_json::json!({}))["ok"], true);
    wait();
    let t = transport(s);
    assert_eq!(t["playing"], true, "{t}");
    assert!(t["position"].as_i64().is_some_and(|p| p > 0), "the playhead moved: {t}");
    assert!(t["device"].is_string(), "{t}");
    wait();
    let inspected = call(s, "session.inspect", None)["result"]["transport"].clone();
    assert!(inspected["position"].as_i64() > t["position"].as_i64(), "inspect follows the player: {inspected} after {t}");

    assert_eq!(run(s, "transport.stop", serde_json::json!({}))["ok"], true);
    let stopped = transport(s);
    assert_eq!(stopped["playing"], false, "{stopped}");
    wait();
    assert_eq!(transport(s)["position"], stopped["position"], "a stopped playhead stays put");
    unsafe { loki_session_free(s) };
}

/// A selection plays once and stops at its end by itself.
#[test]
fn a_selection_plays_to_its_end_and_stops() {
    let s = loki_session_new();
    assert_eq!(call(s, "loki.demo", None)["ok"], true);
    let rate = transport(s)["rate"].as_f64().unwrap_or(48_000.0) as i64;
    let (start, end) = (rate, rate + rate / 20);
    assert_eq!(run(s, "edit.select", serde_json::json!({"start": start, "end": end}))["ok"], true);
    assert_eq!(run(s, "transport.play_selection", serde_json::json!({}))["ok"], true);
    wait();
    let t = transport(s);
    assert_eq!(t["playing"], false, "it stopped at the end: {t}");
    assert!(t["position"].as_i64().is_some_and(|p| p > start), "{t}");
    unsafe { loki_session_free(s) };
}

/// Recording is not built: Record says so instead of answering as if it had started.
#[test]
fn record_is_refused_with_the_reason() {
    let s = loki_session_new();
    let r = run(s, "transport.record", serde_json::json!({}));
    assert_eq!(r["ok"], false, "{r}");
    assert!(r["error"].as_str().is_some_and(|e| e.contains("record")), "{r}");
    assert_eq!(transport(s)["playing"], false);
    unsafe { loki_session_free(s) };
}

/// Replacing the project stops what the old one was playing.
#[test]
fn the_demo_project_stops_playback() {
    let s = loki_session_new();
    assert_eq!(run(s, "transport.toggle", serde_json::json!({}))["ok"], true);
    assert_eq!(transport(s)["playing"], true);
    assert_eq!(call(s, "loki.demo", None)["ok"], true);
    assert_eq!(transport(s)["playing"], false);
    unsafe { loki_session_free(s) };
}
