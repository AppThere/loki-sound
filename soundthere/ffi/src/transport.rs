//! Sound: the engine plays the session. The transport commands (`transport.toggle`, `transport.play`,
//! `transport.locate`, …) queue requests on the engine, as they do for the egui window; here they drive
//! SoundCraft's own player (`soundcraft-playback`: the mix engine on cpal's audio thread). The front end
//! never handles audio: it runs the commands and reads the playhead with `loki.transport` while playing.
//!
//! The player opens the default output device on the first Play, not with the session, so a session
//! that never plays never opens a device. Without a device it runs a silent clock and says so
//! (`silent`), so the playhead still moves at the session's rate.
//!
//! Not here yet: recording (refused with the reason), meters, input monitoring, MIDI devices and the
//! choice of audio device.

use std::panic::{AssertUnwindSafe, catch_unwind};

use serde_json::{Value, json};
use soundcraft_engine::{Engine, TransportRequest};
use soundcraft_playback::{OutputTrouble, Player};
use soundcraft_time::{Range, Samples};

/// What `transport.record` answers: the request is understood, but nothing records it.
pub(crate) const NO_RECORDING: &str = "recording is not available in Loki Sound yet: the engine plays the session but does not record";

#[derive(Default)]
pub(crate) struct Transport {
    player: Option<Player>,
    /// Why the player could not be opened, if it could not (said once per Play).
    failed: Option<String>,
    /// The engine revision the player last got the session at.
    sent_rev: Option<u64>,
    /// What stopped the output last, in words, until the next Play.
    trouble: Option<String>,
}

impl Transport {
    /// Apply the requests the last command queued. `Err` when one asked for what this front end
    /// cannot do (recording), after the others were applied.
    pub(crate) fn apply(&mut self, e: &mut Engine) -> Result<(), String> {
        let mut refused = None;
        for r in std::mem::take(&mut e.transport_requests) {
            match r {
                TransportRequest::ResetSession => {
                    if let Some(p) = &self.player {
                        p.stop();
                        p.set_speed(1.0);
                        p.locate(e.transport.position);
                    }
                    e.transport.playing = false;
                }
                TransportRequest::Play => {
                    if !e.transport.playing {
                        self.play_from_selection(e)?;
                    }
                }
                TransportRequest::PlayFrom(at) => {
                    if e.transport.playing {
                        if let Some(p) = &self.player {
                            soundcraft_mix::cue_streams(e.session(), &[at]);
                            p.play(at, None, None);
                        }
                        e.transport.position = at;
                    } else {
                        self.start(e, at, None, None)?;
                    }
                }
                TransportRequest::Stop | TransportRequest::Pause => self.stop(e),
                TransportRequest::TogglePlay => {
                    if e.transport.playing {
                        self.stop(e);
                    } else {
                        self.play_from_selection(e)?;
                    }
                }
                TransportRequest::Record => refused = Some(NO_RECORDING.to_string()),
                TransportRequest::Locate(at) => {
                    if e.transport.playing
                        && let Some(p) = &self.player
                    {
                        soundcraft_mix::cue_streams(e.session(), &[at]);
                        p.locate(at);
                    }
                    e.transport.position = at;
                }
                TransportRequest::PlaySelection => {
                    // A range plays once and stops at its end; an insertion point plays on from there.
                    let sel = e.session().edit.selection;
                    let end = (!sel.is_empty()).then_some(sel.end);
                    self.start(e, sel.start, end, None)?;
                }
                TransportRequest::HalfSpeed => {
                    if !e.transport.playing {
                        self.play_from_selection(e)?;
                    }
                    if let Some(p) = &self.player {
                        p.set_speed(0.5);
                    }
                }
                TransportRequest::Scrub(at) => e.transport.position = at,
                TransportRequest::AllNotesOff => {}
            }
        }
        self.send_session(e);
        refused.map_or(Ok(()), Err)
    }

    /// Read the playhead back from the player, notice where playback ended or the output failed, and
    /// give the player the session if it changed. Called before every method, so `session.inspect`
    /// shows the playhead where it is.
    pub(crate) fn sync(&mut self, e: &mut Engine) {
        let Some(p) = &self.player else { return };
        // Snapshots and plugin instances the audio thread let go of are freed here, off that thread.
        let _ = p.idle();
        let trouble = p.trouble().map(|t| match t {
            OutputTrouble::Bug => "the audio engine hit an internal error".to_string(),
            OutputTrouble::Gone => format!("“{}” is unavailable", p.device_name),
            OutputTrouble::Stalled => format!("“{}” stopped asking for audio", p.device_name),
        });
        let (still, at) = (p.is_playing(), p.position());
        if let Some(why) = trouble {
            self.trouble = Some(why);
            // The output is gone: the next Play opens it again.
            self.close(e);
            return;
        }
        if e.transport.playing {
            e.transport.position = at;
            if !still {
                // It reached the end of what it was asked to play.
                self.stop(e);
            }
        }
        self.send_session(e);
    }

    /// `loki.transport`: where the playhead is, cheap enough to ask for every frame while playing.
    pub(crate) fn status(&mut self, e: &mut Engine) -> Value {
        self.sync(e);
        let rate = e.session().sample_rate.as_f64();
        let p = self.player.as_ref();
        json!({
            "playing": e.transport.playing,
            "position": e.transport.position,
            "seconds": if rate > 0.0 { e.transport.position as f64 / rate } else { 0.0 },
            "rate": rate,
            "speed": p.map_or(1.0, |p| p.speed()),
            // Null until the first Play opens the output.
            "device": p.map(|p| p.device_name.clone()),
            "device_rate": p.map(|p| p.device_rate),
            "silent": p.map(|p| p.silent),
            "trouble": self.trouble.clone().or_else(|| self.failed.clone()),
        })
    }

    /// Stop the player and the transport, and drop the player (its output device closes with it).
    pub(crate) fn close(&mut self, e: &mut Engine) {
        self.stop(e);
        self.player = None;
        self.sent_rev = None;
    }

    fn play_from_selection(&mut self, e: &mut Engine) -> Result<(), String> {
        let s = e.session();
        let sel = s.edit.selection;
        let (pre, post) = if s.edit.pre_post_roll { (s.edit.pre_roll, s.edit.post_roll) } else { (0, 0) };
        if s.edit.loop_playback && !sel.is_empty() {
            self.start(e, sel.start, None, Some(sel))
        } else if !sel.is_empty() {
            self.start(e, (sel.start - pre).max(0), Some(sel.end + post), None)
        } else {
            self.start(e, (sel.start - pre).max(0), None, None)
        }
    }

    fn start(&mut self, e: &mut Engine, from: Samples, end: Option<Samples>, looped: Option<Range>) -> Result<(), String> {
        self.trouble = None;
        let p = self.open(e)?;
        p.set_speed(1.0);
        match looped {
            Some(l) => soundcraft_mix::cue_streams(e.session(), &[from, l.start]),
            None => soundcraft_mix::cue_streams(e.session(), &[from]),
        }
        p.play(from, end, looped);
        e.transport.playing = true;
        e.transport.position = from;
        Ok(())
    }

    fn stop(&mut self, e: &mut Engine) {
        if let Some(p) = &self.player {
            // Half speed is its own command: Stop must not leave it for the next Play.
            p.set_speed(1.0);
            p.stop();
        }
        let was_playing = e.transport.playing;
        e.transport.playing = false;
        e.transport.recording = false;
        if was_playing && e.session().edit.insertion_follows_playback {
            let at = e.transport.position;
            e.session_mut().edit.selection = Range::point(at);
        }
    }

    /// The player, opened on first use with the session as it is.
    fn open(&mut self, e: &Engine) -> Result<&Player, String> {
        if self.player.is_none() {
            let session = e.session_arc();
            // Opening an output device runs the platform's audio code on this thread; a panic in it
            // (cpal's AAudio host without an Android context, for one) becomes a reason, not a crash.
            match catch_unwind(AssertUnwindSafe(|| Player::new(session))) {
                Ok(p) => {
                    self.failed = None;
                    self.sent_rev = Some(e.revision);
                    self.player = Some(p);
                }
                Err(panic) => {
                    let why = panic
                        .downcast_ref::<&str>()
                        .map(|s| (*s).to_string())
                        .or_else(|| panic.downcast_ref::<String>().cloned())
                        .unwrap_or_else(|| "unknown error".into());
                    let msg = format!("the audio output did not open: {why}");
                    self.failed = Some(msg.clone());
                    return Err(msg);
                }
            }
        }
        self.player.as_ref().ok_or_else(|| "the audio output did not open".to_string())
    }

    fn send_session(&mut self, e: &Engine) {
        if let Some(p) = &self.player
            && self.sent_rev != Some(e.revision)
        {
            self.sent_rev = Some(e.revision);
            p.update_session(e.session_arc());
        }
    }
}
