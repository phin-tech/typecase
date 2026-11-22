//! Driving a GPUI app from outside, with no UI dependency.
//!
//! An app built with Typecase's `driver` feature listens on a Unix socket (`typecase::driver::serve`). Each
//! connection carries one [`Command`] as a line of text, and the app answers with `ok`, perhaps followed by more
//! lines, or `error: ` and why. This crate reads those lines, so the app and its tests agree on them, and
//! [`send`] is the other end, used by the `typecase-drive` binary.

use std::io::{Read as _, Write as _};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What a click or a move is aimed at.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// A point in the window, in points from its top-left corner: half the pixels of a 2x frame.
    Point { x: f32, y: f32 },
    /// The element with this id, as given to `.id(…)` on an element observed with `.test_support()`. The kit's
    /// own components are observed already.
    Id(String),
    /// The element whose accessible label is exactly this.
    Label(String),
}

impl Target {
    /// Reads `120,40` as a point, `#save` as an id and anything else as a label.
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("a click needs somewhere to click: X,Y, #id or a label".into());
        }
        if let Some(id) = text.strip_prefix('#') {
            return Ok(Self::Id(id.to_string()));
        }
        if let Some((x, y)) = text.split_once(',')
            && let (Ok(x), Ok(y)) = (x.trim().parse(), y.trim().parse())
        {
            return Ok(Self::Point { x, y });
        }
        Ok(Self::Label(text.to_string()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
}

/// One thing done to the window, as a person would do it.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// A keystroke in GPUI's spelling, such as `j`, `enter` or `cmd-k`. The app checks the spelling.
    Key(String),
    /// A click, holding modifiers in GPUI's spelling (`cmd`, `cmd-shift`), or none.
    Click {
        target: Target,
        button: Button,
        modifiers: String,
    },
    /// The pointer moves there, which shows what hovering does.
    Move(Target),
    /// What's under the target scrolls by this many points, down when it's positive, as a trackpad would.
    Scroll { target: Target, dy: f32 },
    /// The pointer presses at `from`, moves to `to` with the button down and lets go, as dragging does.
    Drag { from: Target, to: Target },
    /// Text typed a character at a time into whatever has focus.
    Type(String),
    /// Time passing, with the window drawing, for whatever takes frames to load or animate.
    Wait(Duration),
}

/// Half a second, the wait a bare `wait` means.
pub const WAIT: Duration = Duration::from_millis(500);

impl Step {
    /// Reads one step of a step list: `j`, `cmd-k`, `click:X,Y`, `click:#id`, `cmd-click:…`, `right-click:…`,
    /// `move:…`, `scroll:X,Y,DY`, `drag:X1,Y1,X2,Y2`, `type:word`, `wait` (half a second) or `wait:250` (milliseconds).
    pub fn parse(word: &str) -> Result<Self, String> {
        if word == "wait" {
            return Ok(Self::Wait(WAIT));
        }
        if let Some(ms) = word.strip_prefix("wait:") {
            let ms = ms
                .parse()
                .map_err(|_| format!("`{word}`: a wait is in whole milliseconds, as wait:250"))?;
            return Ok(Self::Wait(Duration::from_millis(ms)));
        }
        if let Some(text) = word.strip_prefix("type:") {
            return Ok(Self::Type(text.to_string()));
        }
        if let Some(target) = word.strip_prefix("move:") {
            return Ok(Self::Move(Target::parse(target)?));
        }
        if let Some(rest) = word.strip_prefix("scroll:") {
            let (target, dy) = rest
                .rsplit_once(',')
                .and_then(|(target, dy)| Some((target, dy.trim().parse::<f32>().ok()?)))
                .ok_or_else(|| format!("`{word}`: a scroll is scroll:X,Y,DY or scroll:#id,DY"))?;
            let target = Target::parse(target)?;
            // `scroll:300,200` is a point and a missing distance, not a label.
            if matches!(&target, Target::Label(label) if label.parse::<f32>().is_ok()) {
                return Err(format!(
                    "`{word}`: a scroll is scroll:X,Y,DY or scroll:#id,DY"
                ));
            }
            return Ok(Self::Scroll { target, dy });
        }
        if let Some(rest) = word.strip_prefix("drag:") {
            // Four numbers are two points; otherwise two targets, as drag:#thumb,#end.
            let numbers: Vec<&str> = rest.split(',').collect();
            let (from, to) =
                if numbers.len() == 4 && numbers.iter().all(|n| n.trim().parse::<f32>().is_ok()) {
                    (
                        format!("{},{}", numbers[0], numbers[1]),
                        format!("{},{}", numbers[2], numbers[3]),
                    )
                } else {
                    rest.split_once(',')
                        .map(|(from, to)| (from.to_string(), to.to_string()))
                        .ok_or_else(|| {
                            format!("`{word}`: a drag is drag:X1,Y1,X2,Y2 or drag:#from,#to")
                        })?
                };
            let (from, to) = (Target::parse(&from)?, Target::parse(&to)?);
            // `drag:10,20` is half a point, not two labels.
            let number = |t: &Target| matches!(t, Target::Label(l) if l.parse::<f32>().is_ok());
            if number(&from) || number(&to) {
                return Err(format!(
                    "`{word}`: a drag is drag:X1,Y1,X2,Y2 or drag:#from,#to"
                ));
            }
            return Ok(Self::Drag { from, to });
        }
        if let Some((held, target)) = word.split_once("click:") {
            let (button, held) = match held.strip_suffix("right-") {
                Some(held) => (Button::Right, held),
                None => (Button::Left, held),
            };
            let modifiers = held.strip_suffix('-').unwrap_or(held).to_string();
            if !held.is_empty() && !held.ends_with('-') {
                return Err(format!(
                    "`{word}`: modifiers go before the click, as cmd-click:X,Y"
                ));
            }
            return Ok(Self::Click {
                target: Target::parse(target)?,
                button,
                modifiers,
            });
        }
        let key = if word.ends_with("--") {
            "-"
        } else {
            word.rsplit('-').next().unwrap_or(word)
        };
        if key.chars().count() > 1 && !is_named_key(key) {
            // `cmd-type` held Command; `bogus-word` was only ever a word.
            let held = word[..word.len() - key.len()].trim_end_matches('-');
            let modifiers = [
                "cmd", "ctrl", "alt", "shift", "fn", "super", "win", "control", "option",
                "platform",
            ];
            let typed = if held.split('-').all(|part| modifiers.contains(&part)) {
                key
            } else {
                word
            };
            return Err(format!(
                "`{word}` isn't a key: a word to type is `type:{typed}`, or `type …` on a line of its own"
            ));
        }
        Ok(Self::Key(word.to_string()))
    }

    /// Reads steps separated by spaces, as `CORKBOARD_KEYS` and `MICROFICHE_KEYS` are written.
    pub fn parse_all(text: &str) -> Result<Vec<Self>, String> {
        text.split_whitespace().map(Self::parse).collect()
    }
}

/// Whether `key` is one of the keys GPUI names in words, such as `enter` or `f5`, and not a character.
pub fn is_named_key(key: &str) -> bool {
    const NAMES: [&str; 17] = [
        "enter",
        "escape",
        "tab",
        "backspace",
        "delete",
        "space",
        "up",
        "down",
        "left",
        "right",
        "home",
        "end",
        "pageup",
        "pagedown",
        "insert",
        "menu",
        "capslock",
    ];
    NAMES.contains(&key)
        || key
            .strip_prefix('f')
            .and_then(|n| n.parse::<u8>().ok())
            .is_some_and(|n| (1..=35).contains(&n))
}

/// Which window commands act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    /// The newest window open, which is the one a command such as Settings just opened.
    Newest,
    /// The window at this place in the order they were opened, from 0.
    At(usize),
}

/// A line sent to the app.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// What the app answers to, one command a line.
    Help,
    /// Steps, done one after another.
    Steps(Vec<Step>),
    /// A click on the rest of the line, which may be a label with spaces in it.
    Click {
        target: Target,
        button: Button,
        modifiers: String,
    },
    /// The rest of the line typed, spaces and all.
    Type(String),
    /// The window drawn to a PNG at this path, at its own scale.
    Shot(PathBuf),
    /// Frames saved to this folder, `00001.png` on, this many a second, until [`Command::Stop`], with the pointer
    /// and the pressed keys drawn in. A clean recording (`events`) draws neither, counts its frames from
    /// `00000.png`, and writes `events.json` beside them, saying what was done on which frame.
    Record {
        folder: PathBuf,
        fps: u32,
        events: bool,
    },
    /// The recording stopped, once every frame is written; answered with how many there were.
    Stop,
    /// Every window, with its size, marking the one commands act on.
    Windows,
    /// Commands act on this window from now on.
    Window(Which),
    /// Every element the window observes, with its id, role, label and where it is.
    Elements,
    /// The action with this name, as `palette::Toggle`, run from what has focus, perhaps with JSON for its fields.
    Action { name: String, data: Option<String> },
    /// The actions what has focus can run, each with its keys.
    Actions,
    /// Animations that aren't needed shown at their end, for shots that come out the same each time.
    ReduceMotion(bool),
    /// Each command from now on that does something to the app is added to this file, as a script `run` and `demo`
    /// replay; `transcript stop` stops.
    Transcript(Option<PathBuf>),
    /// The app quits.
    Quit,
}

/// The frame rate a `record` gives when it names none.
pub const FPS: u32 = 30;

pub const HELP: &str = "\
help                 this
<steps>              keys and clicks separated by spaces: j cmd-k enter click:X,Y click:#id click:Label
                     cmd-click:… right-click:… move:… scroll:X,Y,DY drag:X1,Y1,X2,Y2
                     type:word wait wait:250
click <target>       X,Y in points, #id, or an accessible label, which may have spaces
right-click <target>
type <text>          the rest of the line, typed into whatever has focus
shot <file.png>      the window, drawn at its own scale
record <folder> [fps] [--events]  frames to the folder until stop, with a pointer drawn where it is;
                     --events leaves it and the keys out and writes events.json, from 00000.png
stop                 finishes the recording and says how many frames
windows              every window and its size; * marks the one commands act on
window <n|newest>    which window commands act on (the newest, until told otherwise)
elements             what the window observes: ids, roles, labels and bounds
action <name> [json] runs an action by name from what has focus, as `action palette::Toggle`
actions              the actions what has focus can run, with their keys
reduce-motion <on|off>  animations shown at their end, for shots that come out the same
transcript <file|stop>  adds each command that does something to the file, a script to replay
quit";

impl Command {
    /// Whether the command does something to the app, and so belongs in a transcript: asking what's there, taking
    /// shots and recording don't.
    pub fn has_effect(&self) -> bool {
        matches!(
            self,
            Self::Steps(_)
                | Self::Click { .. }
                | Self::Type(_)
                | Self::Window(_)
                | Self::Action { .. }
                | Self::ReduceMotion(_)
        )
    }

    pub fn parse(line: &str) -> Result<Self, String> {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        let path = |what: &str| {
            if rest.is_empty() {
                Err(format!("`{word}` needs {what}"))
            } else {
                Ok(PathBuf::from(rest))
            }
        };
        Ok(match word {
            "" => return Err("nothing to do".into()),
            "help" => Self::Help,
            "click" | "right-click" => Self::Click {
                target: Target::parse(rest)?,
                button: if word == "click" {
                    Button::Left
                } else {
                    Button::Right
                },
                modifiers: String::new(),
            },
            "type" => Self::Type(rest.to_string()),
            "shot" => Self::Shot(path("a file to save to")?),
            "record" => {
                let (rest, events) = match rest.strip_suffix("--events") {
                    Some(rest) if rest.is_empty() || rest.ends_with(char::is_whitespace) => {
                        (rest.trim(), true)
                    }
                    _ => (rest, false),
                };
                let (folder, fps) = match rest.rsplit_once(char::is_whitespace) {
                    Some((folder, fps)) if fps.parse::<u32>().is_ok() => {
                        (folder.trim(), fps.parse().unwrap_or(FPS))
                    }
                    _ => (rest, FPS),
                };
                if folder.is_empty() {
                    return Err("`record` needs a folder for the frames".into());
                }
                if fps == 0 || fps > 120 {
                    return Err("a recording is 1 to 120 frames a second".into());
                }
                Self::Record {
                    folder: PathBuf::from(folder),
                    fps,
                    events,
                }
            }
            "stop" => Self::Stop,
            "windows" => Self::Windows,
            "window" => Self::Window(match rest {
                "" | "newest" => Which::Newest,
                n => Which::At(
                    n.parse()
                        .map_err(|_| format!("`window {n}`: a window is a number or `newest`"))?,
                ),
            }),
            "elements" => Self::Elements,
            "action" => {
                let (name, data) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
                if name.is_empty() {
                    return Err(
                        "`action` needs an action's name, as palette::Toggle; `actions` lists them"
                            .into(),
                    );
                }
                let data = data.trim();
                Self::Action {
                    name: name.to_string(),
                    data: (!data.is_empty()).then(|| data.to_string()),
                }
            }
            "actions" => Self::Actions,
            "reduce-motion" => Self::ReduceMotion(match rest {
                "on" | "" => true,
                "off" => false,
                _ => return Err("`reduce-motion` is on or off".into()),
            }),
            "transcript" => Self::Transcript(match rest {
                "stop" => None,
                _ => Some(path("a file to write to, or `stop`")?),
            }),
            "quit" => Self::Quit,
            _ => Self::Steps(Step::parse_all(line)?),
        })
    }
}

/// Sends one command and returns what the app said after `ok`, or `Err` with what it said was wrong.
///
/// A relative path in `shot` or `record` is made absolute here, since the app's working folder isn't the caller's.
pub fn send(socket: &Path, line: &str) -> Result<String, String> {
    let line = absolute_paths(line);
    let mut stream = UnixStream::connect(socket)
        .map_err(|error| format!("couldn't reach the app at {}: {error}", socket.display()))?;
    writeln!(stream, "{line}").map_err(|error| format!("couldn't send `{line}`: {error}"))?;
    stream
        .shutdown(std::net::Shutdown::Write)
        .map_err(|error| error.to_string())?;
    let mut reply = String::new();
    stream
        .read_to_string(&mut reply)
        .map_err(|error| format!("no answer to `{line}`: {error}"))?;
    let reply = reply.trim_end();
    match reply.strip_prefix("ok") {
        Some(rest) => Ok(rest.trim_start_matches([' ', '\n']).to_string()),
        None => Err(reply
            .strip_prefix("error: ")
            .unwrap_or(if reply.is_empty() {
                "the app closed the connection without answering"
            } else {
                reply
            })
            .to_string()),
    }
}

/// Waits up to `limit` for the app to answer on `socket`, as it does once its first window is open.
pub fn wait_for(socket: &Path, limit: Duration) -> Result<(), String> {
    let started = std::time::Instant::now();
    loop {
        match send(socket, "windows") {
            Ok(_) => return Ok(()),
            Err(why) if started.elapsed() >= limit => return Err(why),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// Reads a script: one command a line, with blank lines and lines starting with `#` left out.
pub fn script(text: &str) -> Vec<&str> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

fn absolute_paths(line: &str) -> String {
    let line = line.trim();
    let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    if !matches!(word, "shot" | "record" | "transcript") || matches!(rest.trim(), "" | "stop") {
        return line.to_string();
    }
    let rest = rest.trim();
    let path = Path::new(rest.split_whitespace().next().unwrap_or(rest));
    if path.is_absolute() {
        return line.to_string();
    }
    let Ok(here) = std::env::current_dir() else {
        return line.to_string();
    };
    format!("{word} {}", here.join(rest).display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_list_reads_keys_clicks_typing_and_waits() {
        assert_eq!(
            Step::parse_all("cmd-k type:inbox enter wait wait:250").unwrap(),
            vec![
                Step::Key("cmd-k".into()),
                Step::Type("inbox".into()),
                Step::Key("enter".into()),
                Step::Wait(WAIT),
                Step::Wait(Duration::from_millis(250)),
            ]
        );
    }

    #[test]
    fn a_click_is_aimed_at_a_point_an_id_or_a_label() {
        let click = |target| Step::Click {
            target,
            button: Button::Left,
            modifiers: String::new(),
        };
        assert_eq!(
            Step::parse("click:120,40.5").unwrap(),
            click(Target::Point { x: 120., y: 40.5 })
        );
        assert_eq!(
            Step::parse("click:#save").unwrap(),
            click(Target::Id("save".into()))
        );
        assert_eq!(
            Step::parse("click:Save").unwrap(),
            click(Target::Label("Save".into()))
        );
    }

    #[test]
    fn a_scroll_and_a_drag_are_aimed_at_points_or_ids() {
        assert_eq!(
            Step::parse("scroll:300,200,-120").unwrap(),
            Step::Scroll {
                target: Target::Point { x: 300., y: 200. },
                dy: -120.
            }
        );
        assert_eq!(
            Step::parse("scroll:#list,80").unwrap(),
            Step::Scroll {
                target: Target::Id("list".into()),
                dy: 80.
            }
        );
        assert_eq!(
            Step::parse("drag:10,20,30,40").unwrap(),
            Step::Drag {
                from: Target::Point { x: 10., y: 20. },
                to: Target::Point { x: 30., y: 40. }
            }
        );
        assert_eq!(
            Step::parse("drag:#thumb,#end").unwrap(),
            Step::Drag {
                from: Target::Id("thumb".into()),
                to: Target::Id("end".into())
            }
        );
        assert!(Step::parse("scroll:300,200").is_err());
        assert!(Step::parse("drag:10,20").is_err());
    }

    #[test]
    fn a_click_holds_the_modifiers_written_before_it() {
        assert_eq!(
            Step::parse("cmd-shift-click:10,20").unwrap(),
            Step::Click {
                target: Target::Point { x: 10., y: 20. },
                button: Button::Left,
                modifiers: "cmd-shift".into(),
            }
        );
        assert_eq!(
            Step::parse("cmd-right-click:#row").unwrap(),
            Step::Click {
                target: Target::Id("row".into()),
                button: Button::Right,
                modifiers: "cmd".into(),
            }
        );
    }

    #[test]
    fn a_word_that_isnt_a_key_says_to_type_it() {
        let why = Step::parse("Bender").unwrap_err();
        assert!(why.contains("type:Bender"), "{why}");
        assert!(Step::parse("cmd-type").unwrap_err().contains("`type:type`"));
        assert!(
            Step::parse("bogus-word")
                .unwrap_err()
                .contains("`type:bogus-word`")
        );
        for key in ["enter", "cmd-shift-up", "f12", "cmd--", "k", "ctrl-,"] {
            assert!(Step::parse(key).is_ok(), "{key}");
        }
    }

    #[test]
    fn a_wait_that_isnt_whole_milliseconds_says_so() {
        assert!(
            Step::parse("wait:soon")
                .unwrap_err()
                .contains("milliseconds")
        );
    }

    #[test]
    fn a_click_command_takes_a_label_with_spaces() {
        assert_eq!(
            Command::parse("click Save changes").unwrap(),
            Command::Click {
                target: Target::Label("Save changes".into()),
                button: Button::Left,
                modifiers: String::new(),
            }
        );
    }

    #[test]
    fn a_type_command_keeps_the_spaces_in_the_text() {
        assert_eq!(
            Command::parse("type  Pay rent fri").unwrap(),
            Command::Type("Pay rent fri".into())
        );
    }

    #[test]
    fn a_recording_is_thirty_frames_a_second_unless_it_says() {
        assert_eq!(
            Command::parse("record /tmp/frames").unwrap(),
            Command::Record {
                folder: "/tmp/frames".into(),
                fps: FPS,
                events: false
            }
        );
        assert_eq!(
            Command::parse("record /tmp/my frames 12").unwrap(),
            Command::Record {
                folder: "/tmp/my frames".into(),
                fps: 12,
                events: false
            }
        );
        assert_eq!(
            Command::parse("record /tmp/my frames 12 --events").unwrap(),
            Command::Record {
                folder: "/tmp/my frames".into(),
                fps: 12,
                events: true
            }
        );
        assert_eq!(
            Command::parse("record /tmp/frames --events").unwrap(),
            Command::Record {
                folder: "/tmp/frames".into(),
                fps: FPS,
                events: true
            }
        );
        assert!(Command::parse("record /tmp/frames 0").is_err());
    }

    #[test]
    fn a_window_is_chosen_by_number_or_as_the_newest() {
        assert_eq!(
            Command::parse("window 1").unwrap(),
            Command::Window(Which::At(1))
        );
        assert_eq!(
            Command::parse("window newest").unwrap(),
            Command::Window(Which::Newest)
        );
        assert!(Command::parse("window main").is_err());
    }

    #[test]
    fn an_action_is_named_with_json_for_its_fields_if_it_has_any() {
        assert_eq!(
            Command::parse("action palette::Toggle").unwrap(),
            Command::Action {
                name: "palette::Toggle".into(),
                data: None
            }
        );
        assert_eq!(
            Command::parse(r#"action list::Go {"to": 3}"#).unwrap(),
            Command::Action {
                name: "list::Go".into(),
                data: Some(r#"{"to": 3}"#.into())
            }
        );
    }

    #[test]
    fn a_transcript_keeps_what_was_done_and_not_what_was_asked() {
        for line in [
            "cmd-k type:inbox",
            "click Save",
            "type hello",
            "action a::B",
            "window 1",
        ] {
            assert!(Command::parse(line).unwrap().has_effect(), "{line}");
        }
        for line in [
            "elements",
            "windows",
            "shot /tmp/a.png",
            "record /tmp/f",
            "stop",
            "help",
        ] {
            assert!(!Command::parse(line).unwrap().has_effect(), "{line}");
        }
    }

    #[test]
    fn a_transcript_stops_when_told() {
        assert_eq!(
            Command::parse("transcript stop").unwrap(),
            Command::Transcript(None)
        );
        assert_eq!(
            Command::parse("transcript /tmp/session.script").unwrap(),
            Command::Transcript(Some("/tmp/session.script".into()))
        );
    }

    #[test]
    fn a_line_that_isnt_a_command_is_steps() {
        assert_eq!(
            Command::parse("j j enter").unwrap(),
            Command::Steps(vec![
                Step::Key("j".into()),
                Step::Key("j".into()),
                Step::Key("enter".into())
            ])
        );
    }

    #[test]
    fn a_script_leaves_out_blank_lines_and_comments() {
        assert_eq!(
            script("# open the palette\ncmd-k\n\n  type inbox  \n"),
            vec!["cmd-k", "type inbox"]
        );
    }

    #[test]
    fn a_relative_path_is_made_absolute_before_its_sent() {
        let here = std::env::current_dir().unwrap();
        assert_eq!(
            absolute_paths("shot out.png"),
            format!("shot {}", here.join("out.png").display())
        );
        assert_eq!(absolute_paths("shot /tmp/out.png"), "shot /tmp/out.png");
        assert_eq!(absolute_paths("cmd-k"), "cmd-k");
    }
}
