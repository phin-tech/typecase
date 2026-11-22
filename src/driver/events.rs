//! What a clean recording says was done on which frame, as `events.json`, so a video editor can draw its own
//! pointer, click rings and key caps over frames that have none. The shape is the one Red Pen's own recorder writes
//! and demoreel reads: `{"fps":30,"frames":N,"events":[{"frame":15,"kind":"key","key":"cmd-k"},…]}`, with
//! positions in the window's points from its top-left corner.

/// One thing done to the window.
#[derive(Debug, PartialEq)]
pub(super) enum Event {
    /// A key, written as `cmd-k`, `shift-enter` or `escape`. Typed text is a key a character.
    Key(String),
    /// A click at a point, holding what was written before `click:` in the step: `cmd-`, `right-`, or nothing.
    Click { x: f32, y: f32, held: String },
    /// The pointer arriving at a point to hover there.
    Hover { x: f32, y: f32 },
    /// What's at a point scrolling by `dy` points, down when it's positive.
    Scroll { x: f32, y: f32, dy: f32 },
    /// A press at one point, dragged to another.
    Drag { x: f32, y: f32, x2: f32, y2: f32 },
}

/// The events of a recording so far.
pub(super) struct Events {
    fps: u32,
    lines: Vec<String>,
}

impl Events {
    pub(super) fn new(fps: u32) -> Self {
        Self {
            fps,
            lines: Vec::new(),
        }
    }

    /// Notes `event` as happening on `frame`, the number of the frame file that shows it first.
    pub(super) fn note(&mut self, frame: u32, event: &Event) {
        let text = |s: &str| serde_json::to_string(s).unwrap_or_default();
        self.lines.push(match event {
            Event::Key(key) => format!(r#"{{"frame":{frame},"kind":"key","key":{}}}"#, text(key)),
            Event::Click { x, y, held } => format!(
                r#"{{"frame":{frame},"kind":"click","x":{x},"y":{y},"held":{}}}"#,
                text(held)
            ),
            Event::Hover { x, y } => {
                format!(r#"{{"frame":{frame},"kind":"hover","x":{x},"y":{y}}}"#)
            }
            Event::Scroll { x, y, dy } => {
                format!(r#"{{"frame":{frame},"kind":"scroll","x":{x},"y":{y},"dy":{dy}}}"#)
            }
            Event::Drag { x, y, x2, y2 } => {
                format!(r#"{{"frame":{frame},"kind":"drag","x":{x},"y":{y},"x2":{x2},"y2":{y2}}}"#)
            }
        });
    }

    /// The file's text, for a recording of `frames` frames, an event to a line.
    pub(super) fn json(&self, frames: u32) -> String {
        format!(
            "{{\"fps\":{},\"frames\":{frames},\"events\":[\n{}\n]}}\n",
            self.fps,
            self.lines.join(",\n")
        )
    }
}

/// The name a typed character goes by as a key, as the driver presses it.
pub(super) fn typed_key(character: char) -> String {
    match character {
        ' ' => "space".into(),
        '\n' => "enter".into(),
        '\t' => "tab".into(),
        c => c.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Event, Events, typed_key};

    #[test]
    fn the_events_are_written_in_the_shape_demoreel_reads() {
        let mut events = Events::new(30);
        events.note(15, &Event::Key("cmd-k".into()));
        events.note(
            76,
            &Event::Click {
                x: 552.,
                y: 312.5,
                held: String::new(),
            },
        );
        events.note(90, &Event::Hover { x: 40., y: 40. });
        events.note(
            100,
            &Event::Scroll {
                x: 300.,
                y: 200.,
                dy: -120.,
            },
        );
        events.note(
            110,
            &Event::Drag {
                x: 10.,
                y: 20.,
                x2: 30.,
                y2: 40.5,
            },
        );
        let json: serde_json::Value = serde_json::from_str(&events.json(120)).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "fps": 30,
                "frames": 120,
                "events": [
                    {"frame": 15, "kind": "key", "key": "cmd-k"},
                    {"frame": 76, "kind": "click", "x": 552, "y": 312.5, "held": ""},
                    {"frame": 90, "kind": "hover", "x": 40, "y": 40},
                    {"frame": 100, "kind": "scroll", "x": 300, "y": 200, "dy": -120},
                    {"frame": 110, "kind": "drag", "x": 10, "y": 20, "x2": 30, "y2": 40.5},
                ]
            })
        );
    }

    #[test]
    fn a_key_with_a_quote_in_it_stays_valid_json() {
        let mut events = Events::new(30);
        events.note(0, &Event::Key("\"".into()));
        assert!(serde_json::from_str::<serde_json::Value>(&events.json(1)).is_ok());
    }

    #[test]
    fn a_recording_with_nothing_done_still_writes_a_list() {
        let json: serde_json::Value = serde_json::from_str(&Events::new(24).json(0)).unwrap();
        assert_eq!(json["fps"], 24);
        assert_eq!(json["events"], serde_json::json!([]));
    }

    #[test]
    fn typed_whitespace_is_named_as_the_keys_it_is() {
        assert_eq!(typed_key(' '), "space");
        assert_eq!(typed_key('\n'), "enter");
        assert_eq!(typed_key('B'), "B");
    }
}
