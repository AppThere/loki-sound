//! What is SoundCraft's own: the session and how methods reach it. The arrangement is drawn by the
//! front end from `session.inspect`, so there is no bitmap surface. The engine plays the session
//! itself (`transport.rs`).

use serde_json::{Value, json};
use soundcraft_automation::{Backend, Headless};
use soundcraft_engine::Engine;

use craft_loki_ffi::{LokiApp, Rendered};

use crate::transport::Transport;

pub struct Inner {
    h: Headless,
    t: Transport,
}

/// A session with a new, empty project. The person runs the app on their own machine, so file access
/// is not confined to roots.
pub(crate) fn new() -> Inner {
    Inner { h: Headless::new(Engine::default()), t: Transport::default() }
}

/// Every control-protocol method the headless backend answers (`engine.execute`, `engine.commands`,
/// `session.inspect`, …); `loki.demo`, which replaces the project with the engine's demo one; and
/// `loki.transport`, the playhead while the engine plays (see `transport.rs`).
pub(crate) fn call(inner: &mut Inner, method: &str, params: Value) -> Result<Value, String> {
    // The playhead moves on the audio thread: bring it into the session before anything reads it.
    inner.t.sync(&mut inner.h.engine);
    if method == "loki.demo" {
        inner.t.close(&mut inner.h.engine);
        inner.h = Headless::new(soundcraft_engine::demo::demo_engine());
        return Ok(json!({"ok": true}));
    }
    if method == "loki.transport" {
        return Ok(inner.t.status(&mut inner.h.engine));
    }
    // `session.inspect` is a control-protocol method, not a command; the front end reads it as a state
    // command, so `engine.execute` reaches it too and the listing names it.
    if method == "engine.execute" && params.get("command").and_then(Value::as_str) == Some("session.inspect") {
        return inner.h.call("session.inspect", params.get("params").cloned().unwrap_or_else(|| json!({})));
    }
    if matches!(method, "engine.execute" | "command") {
        return execute(inner, method, params);
    }
    if method == "engine.commands" {
        let mut list = inner.h.call(method, params)?;
        if let Some(a) = list.as_array_mut().filter(|a| !a.iter().any(|c| c.get("id").and_then(Value::as_str) == Some("session.inspect"))) {
            a.push(json!({"id": "session.inspect", "label": "Inspect Session", "menu": [], "shortcut": null, "params": "{detail?: full}",
                "undoable": false, "journal": false}));
        }
        return Ok(list);
    }
    inner.h.call(method, params)
}

/// A command, run as the headless backend runs it, except that the transport requests it queues reach
/// the player instead of being dropped.
fn execute(inner: &mut Inner, method: &str, params: Value) -> Result<Value, String> {
    let Some(id) = params.get("command").or_else(|| params.get("id")).and_then(Value::as_str) else {
        return inner.h.call(method, params);
    };
    // The backend's own answer for what needs the egui window.
    if soundcraft_engine::cmd::needs_window(id) {
        return inner.h.call(method, params);
    }
    let p = params.get("params").cloned().unwrap_or_else(|| json!({}));
    let done = inner.h.engine.execute(id, &p).map_err(|e| e.to_string());
    let played = inner.t.apply(&mut inner.h.engine);
    let answer = done?;
    played.map(|()| answer)
}

/// Nothing is queued for the front end yet (the playbook's phase 6).
pub(crate) fn ui_requests(_inner: &mut Inner) -> Value {
    json!([])
}

/// `timeline`: drawn by the front end from `session.inspect`; the engine has no picture of it.
pub(crate) fn surface(_inner: &mut Inner) -> Value {
    json!({"kind": "timeline", "pages": 0, "current": 0})
}

pub(crate) fn render(_inner: &mut Inner, _page: u32, _scale: f32, _max_pixels: u64) -> Option<Rendered> {
    None
}

impl LokiApp for Inner {
    fn new_session() -> Self {
        new()
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        call(self, method, params)
    }

    fn surface(&mut self) -> Value {
        surface(self)
    }

    fn ui_requests(&mut self) -> Value {
        ui_requests(self)
    }

    fn render(&mut self, page: u32, scale: f32, max_pixels: u64) -> Option<Rendered> {
        render(self, page, scale, max_pixels)
    }
}
