//! C ABI over the SoundCraft engine, for SoundThere's Kotlin Multiplatform front end.
//!
//! The same six functions as Loki Text's (`loki-text/loki-text/ffi` in the WordCraft fork, and the
//! playbook's §4 there). Everything the UI does is a command or a control-protocol method, so one
//! JSON call covers it:
//!
//! * [`loki_session_new`] / [`loki_session_free`]: an in-process editing session.
//! * [`loki_call`]: `method` + JSON `params` in, `{"ok":true,"result":…}` or
//!   `{"ok":false,"error":"…"}` out (free with [`loki_string_free`]).
//! * [`loki_render_page`]: one page of the surface (an open document) as straight-alpha RGBA8 (free with
//!   [`loki_buffer_free`]).
//!
//! Front-end-only methods, prefixed `loki.`:
//!
//! * `loki.commandState`: `{"disabled": {id: reason}, "on": []}`, from the engine's own enabled checks.
//! * `loki.uiRequests`: what commands asked the front end to do since the last call; reading clears.
//! * `loki.surface`: `{"kind", "pages", "current"}`: what [`loki_render_page`] draws.
//! * `loki.transport`: `{"playing", "position", "seconds", "rate", "device", "silent", "trouble", …}`:
//!   the playhead while the engine plays the session. Play, Stop and Locate are the engine's own
//!   `transport.*` commands, through `engine.execute`; the sound never crosses this interface.
//!
//! What is the app's own is in `app.rs`. The functions themselves, the same for every Craft engine,
//! come from `craft-loki-ffi` in craft-libs, through `export_c_abi!`; its pointer handling is the one
//! `unsafe` area here.
//!
//! Never crash: every entry point catches panics and reports them as errors; null and non-UTF-8
//! arguments are errors, not UB.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

#[cfg(target_os = "android")]
mod android;
mod app;
mod transport;

craft_loki_ffi::export_c_abi!(app::Inner);

#[cfg(test)]
mod tests;
