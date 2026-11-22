//! Driving the app from outside while it runs, for screenshots, demos and an agent looking at its work.
//!
//! [`serve`] listens on a Unix socket for the commands `typecase-drive` reads, one a connection: keys, typing,
//! clicks on a point, an element's id or its accessible label, shots of a window drawn to a PNG, and recordings,
//! frame by frame, that `typecase-drive demo` makes a GIF or MP4. The windows can stay hidden: the driver draws
//! them itself, so nothing takes focus and no screen recording permission is needed.
//!
//! It's built only with the `driver` feature, which turns on gpui-kit's `test-support`, so an app keeps it out of
//! the build it releases.

mod caption;
mod events;

use std::cell::RefCell;
use std::io::{BufRead as _, BufReader, Write as _};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use events::{Event, Events, typed_key};
use futures::StreamExt as _;
use futures::channel::mpsc as channel;
use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::*;
use image::RgbaImage;
use typecase_drive::{Button, Command, HELP, Step, Target, Which};

/// How long a click glides the pointer to where it clicks, in a recording, so the viewer can follow it.
const GLIDE: Duration = Duration::from_millis(350);
/// The pause after each step in a recording, so each one shows before the next.
const BEAT: Duration = Duration::from_millis(120);
/// The pause between typed characters in a recording.
const KEYSTROKE: Duration = Duration::from_millis(55);
/// How many frames a scroll is spread over in a recording.
const SCROLL_SLICES: u32 = 10;
/// How many moves a drag takes between the press and the release.
const DRAG_STEPS: u32 = 8;
/// How often a wait draws the windows, which don't draw themselves while hidden.
const FRAME: Duration = Duration::from_millis(16);

/// One line read from a connection, and where its answer goes.
struct Request {
    line: String,
    reply: mpsc::Sender<String>,
}

/// Listens on `socket` and does what each connection says, until the app quits.
///
/// A file left at `socket` by an earlier run is replaced. Commands act on the newest window, or the one `window`
/// chose, so the app should have opened its first window before a script starts. It serves once an app: a second
/// call is an error, since the first already answers for every window.
pub fn serve(socket: impl Into<PathBuf>, cx: &mut App) -> std::io::Result<()> {
    if cx.has_global::<Serving>() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "the driver is already serving this app",
        ));
    }
    cx.set_global(Serving);
    let socket = socket.into();
    if let Some(folder) = socket.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let _ = std::fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket)?;
    tracing::info!("driver listening on {}", socket.display());
    let (requests, mut incoming) = channel::unbounded::<Request>();
    std::thread::Builder::new()
        .name("typecase-driver".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut line = String::new();
                if BufReader::new(&stream).read_line(&mut line).is_err() {
                    continue;
                }
                let (reply, answer) = mpsc::channel();
                if requests.unbounded_send(Request { line, reply }).is_err() {
                    break;
                }
                // The connection waits for its answer, so a script's lines happen one after another.
                if let Ok(answer) = answer.recv() {
                    let _ = (&stream).write_all(answer.as_bytes());
                }
            }
        })?;
    cx.spawn(async move |cx| {
        let driver = Rc::new(Driver::new(socket));
        while let Some(request) = incoming.next().await {
            let line = request.line.trim().to_string();
            let quit = line == "quit";
            let answer = match Command::parse(&line) {
                Ok(command) => {
                    let has_effect = command.has_effect();
                    let answer = driver.run(command, cx).await;
                    // Only what worked, so the transcript replays without stopping at a mistake.
                    if has_effect && answer.is_ok() {
                        driver.transcribe(&line);
                    }
                    answer
                }
                Err(why) => Err(why),
            };
            let answer = match answer {
                Ok(text) if text.is_empty() => "ok\n".to_string(),
                Ok(text) => format!("ok\n{text}\n"),
                Err(why) => {
                    tracing::warn!("driver: `{line}`: {why}");
                    format!("error: {why}\n")
                }
            };
            let _ = request.reply.send(answer);
            if quit {
                // The answer goes out before the app does.
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                cx.update(|cx| cx.quit());
            }
        }
    })
    // The driver answers for the app as long as it runs, and `Serving` keeps it to one.
    .detach();
    Ok(())
}

/// Marks an app the driver serves, so it's served once.
struct Serving;

impl Global for Serving {}

struct Driver {
    socket: PathBuf,
    state: RefCell<State>,
}

#[derive(Default)]
struct State {
    which: Option<Which>,
    /// Where the pointer is, in the window's points, once something has moved it.
    pointer: Option<Point<Pixels>>,
    recording: Option<Recording>,
    /// Where each command that does something goes, once `transcript` names a file.
    transcript: Option<PathBuf>,
    /// The keys a recording shows as they're pressed.
    caption: caption::Caption,
}

struct Recording {
    folder: PathBuf,
    frames: Arc<Mutex<Frames>>,
    task: Task<()>,
}

/// What a recording has written so far, kept apart from the task so `stop` can wait for the writers.
struct Frames {
    sent: u32,
    /// The number of the first frame file: 1, or 0 for a clean recording, so its frame numbers are the video's.
    origin: u32,
    /// What was done on which frame, for a clean recording.
    events: Option<Events>,
    writers: Vec<std::thread::JoinHandle<Result<(), String>>>,
    queue: Option<mpsc::Sender<(u32, Arc<RgbaImage>)>>,
}

type Answer = Result<String, String>;

impl Driver {
    fn new(socket: PathBuf) -> Self {
        Self {
            socket,
            state: RefCell::default(),
        }
    }

    fn is_recording(&self) -> bool {
        self.state.borrow().recording.is_some()
    }

    async fn run(self: &Rc<Self>, command: Command, cx: &mut AsyncApp) -> Answer {
        match command {
            Command::Help => Ok(HELP.into()),
            Command::Steps(steps) => {
                for step in steps {
                    self.step(step, cx).await?;
                }
                Ok(String::new())
            }
            Command::Click {
                target,
                button,
                modifiers,
            } => {
                self.step(
                    Step::Click {
                        target,
                        button,
                        modifiers,
                    },
                    cx,
                )
                .await
            }
            Command::Type(text) => self.step(Step::Type(text), cx).await,
            Command::Shot(path) => self.shot(&path, cx).await,
            Command::Record {
                folder,
                fps,
                events,
            } => self.record(&folder, fps, events, cx),
            Command::Stop => self.stop(),
            Command::Windows => self.windows(cx),
            Command::Window(which) => {
                // Checked now, so a window that isn't there is an error here and not at the next command.
                self.choose(Some(which), cx)?;
                self.state.borrow_mut().which = Some(which);
                Ok(String::new())
            }
            Command::Elements => self.elements(cx),
            Command::Action { name, data } => {
                let data = data
                    .map(|data| serde_json::from_str(&data))
                    .transpose()
                    .map_err(|error| format!("`{name}`'s fields aren't JSON: {error}"))?;
                let action = cx
                    .update(|cx| cx.build_action(&name, data))
                    .map_err(|error| format!("{error}; `actions` lists what can run here"))?;
                self.in_window(cx, |window, cx| {
                    window.dispatch_action(action, cx);
                    Ok(())
                })?;
                // The action runs once the window has finished what it's doing, so give it a few frames.
                self.pause(Duration::from_millis(100), cx).await;
                Ok(String::new())
            }
            Command::Actions => self.in_window(cx, |window, cx| {
                window.render_frame(cx);
                let mut lines: Vec<String> = window
                    .available_actions(cx)
                    .iter()
                    .map(|action| {
                        if window.bindings_for_action(action.as_ref()).is_empty() {
                            action.name().to_string()
                        } else {
                            format!(
                                "{}  {}",
                                action.name(),
                                window.keystroke_text_for(action.as_ref(), cx)
                            )
                        }
                    })
                    .collect();
                lines.sort();
                lines.dedup();
                Ok(lines.join("\n"))
            }),
            Command::ReduceMotion(reduce) => {
                cx.update(|cx| cx.set_reduce_motion(reduce));
                Ok(String::new())
            }
            Command::Transcript(file) => {
                if let Some(file) = &file {
                    if let Some(folder) = file.parent() {
                        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
                    }
                    append(
                        file,
                        "# A transcript of typecase-drive commands: replay it with `run`, or record it with `demo`.",
                    )?;
                }
                self.state.borrow_mut().transcript = file;
                Ok(String::new())
            }
            Command::Quit => {
                let _ = self.stop();
                let _ = std::fs::remove_file(&self.socket);
                Ok(String::new())
            }
        }
    }

    fn transcribe(&self, line: &str) {
        let Some(file) = self.state.borrow().transcript.clone() else {
            return;
        };
        if let Err(why) = append(&file, line) {
            tracing::warn!("driver: {why}");
        }
    }

    /// The window commands act on: the one chosen, or the newest.
    fn window(&self, cx: &mut AsyncApp) -> Result<AnyWindowHandle, String> {
        let which = self.state.borrow().which;
        self.choose(which, cx)
    }

    fn choose(&self, which: Option<Which>, cx: &mut AsyncApp) -> Result<AnyWindowHandle, String> {
        let windows = cx.update(|cx| cx.windows());
        match which.unwrap_or(Which::Newest) {
            Which::Newest => windows
                .last()
                .copied()
                .ok_or_else(|| "no window is open".into()),
            Which::At(n) => windows.get(n).copied().ok_or_else(|| {
                format!("there's no window {n}: {} are open, from 0", windows.len())
            }),
        }
    }

    fn in_window<R>(
        &self,
        cx: &mut AsyncApp,
        f: impl FnOnce(&mut Window, &mut App) -> Result<R, String>,
    ) -> Result<R, String> {
        let window = self.window(cx)?;
        cx.update(|cx| window.update(cx, |_, window, cx| f(window, cx)))
            .map_err(|_| "the window closed".to_string())?
    }

    async fn pause(&self, length: Duration, cx: &mut AsyncApp) {
        let started = Instant::now();
        // A recording draws its window itself, each frame.
        let recording = self.is_recording();
        while started.elapsed() < length {
            if !recording {
                redraw(cx);
            }
            cx.background_executor()
                .timer(FRAME.min(length.saturating_sub(started.elapsed())))
                .await;
        }
    }

    /// Notes an event on the next frame the recording saves, if it's a clean one.
    fn note(&self, event: &Event) {
        let state = self.state.borrow();
        let Some(recording) = &state.recording else {
            return;
        };
        let Ok(mut frames) = recording.frames.lock() else {
            return;
        };
        let frame = frames.sent + frames.origin;
        if let Some(events) = frames.events.as_mut() {
            events.note(frame, event);
        }
    }

    async fn step(self: &Rc<Self>, step: Step, cx: &mut AsyncApp) -> Answer {
        let recording = self.is_recording();
        match step {
            Step::Key(key) => {
                let keystroke = keystroke(&key)?;
                if recording {
                    self.state.borrow_mut().caption.key(&key);
                    self.note(&Event::Key(key));
                }
                self.in_window(cx, |window, cx| {
                    window.dispatch_keystroke(keystroke, cx);
                    window.render_frame(cx);
                    Ok(())
                })?;
            }
            Step::Type(text) => {
                for character in text.chars() {
                    let keystroke = typed(character)?;
                    if recording {
                        self.state.borrow_mut().caption.typed(character);
                        self.note(&Event::Key(typed_key(character)));
                    }
                    self.in_window(cx, |window, cx| {
                        window.dispatch_keystroke(keystroke, cx);
                        window.render_frame(cx);
                        Ok(())
                    })?;
                    if recording {
                        self.pause(KEYSTROKE, cx).await;
                    }
                }
            }
            Step::Wait(length) => self.pause(length, cx).await,
            Step::Move(target) => {
                let to = self.locate(&target, cx)?;
                self.glide(to, cx).await?;
                self.note(&Event::Hover {
                    x: f32::from(to.x),
                    y: f32::from(to.y),
                });
            }
            Step::Scroll { target, dy } => {
                let at = self.locate(&target, cx)?;
                self.glide(at, cx).await?;
                self.note(&Event::Scroll {
                    x: f32::from(at.x),
                    y: f32::from(at.y),
                    dy,
                });
                // A recording spreads it over frames, as a trackpad's is, so the clip shows it moving.
                let slices = if recording { SCROLL_SLICES } else { 1 };
                for _ in 0..slices {
                    self.in_window(cx, |window, cx| {
                        scroll(window, at, dy / slices as f32, cx);
                        Ok(())
                    })?;
                    if recording {
                        self.pause(Duration::from_millis(33), cx).await;
                    }
                }
            }
            Step::Drag { from, to } => {
                let start = self.locate(&from, cx)?;
                let end = self.locate(&to, cx)?;
                self.glide(start, cx).await?;
                self.note(&Event::Drag {
                    x: f32::from(start.x),
                    y: f32::from(start.y),
                    x2: f32::from(end.x),
                    y2: f32::from(end.y),
                });
                self.in_window(cx, |window, cx| {
                    press(
                        window,
                        start,
                        MouseButton::Left,
                        Modifiers::default(),
                        true,
                        cx,
                    );
                    Ok(())
                })?;
                for step in 1..=DRAG_STEPS {
                    let t = step as f32 / DRAG_STEPS as f32;
                    let at = point(
                        start.x + (end.x - start.x) * t,
                        start.y + (end.y - start.y) * t,
                    );
                    self.state.borrow_mut().pointer = Some(at);
                    self.in_window(cx, |window, cx| {
                        window.dispatch_event(
                            PlatformInput::MouseMove(MouseMoveEvent {
                                position: at,
                                pressed_button: Some(MouseButton::Left),
                                modifiers: Modifiers::default(),
                            }),
                            cx,
                        );
                        window.render_frame(cx);
                        Ok(())
                    })?;
                    if recording {
                        self.pause(Duration::from_millis(33), cx).await;
                    }
                }
                self.in_window(cx, |window, cx| {
                    press(
                        window,
                        end,
                        MouseButton::Left,
                        Modifiers::default(),
                        false,
                        cx,
                    );
                    Ok(())
                })?;
            }
            Step::Click {
                target,
                button,
                modifiers,
            } => {
                let to = self.locate(&target, cx)?;
                let held_words = modifiers.clone();
                let modifiers = if modifiers.is_empty() {
                    Modifiers::default()
                } else {
                    keystroke(&format!("{modifiers}-a"))?.modifiers
                };
                let button = match button {
                    Button::Left => MouseButton::Left,
                    Button::Right => MouseButton::Right,
                };
                self.glide(to, cx).await?;
                self.note(&Event::Click {
                    x: f32::from(to.x),
                    y: f32::from(to.y),
                    held: format!(
                        "{}{}",
                        if held_words.is_empty() {
                            String::new()
                        } else {
                            format!("{held_words}-")
                        },
                        if button == MouseButton::Right {
                            "right-"
                        } else {
                            ""
                        }
                    ),
                });
                self.in_window(cx, |window, cx| {
                    held(window, modifiers, cx);
                    press(window, to, button, modifiers, true, cx);
                    Ok(())
                })?;
                if recording {
                    // A press a viewer can see.
                    self.pause(Duration::from_millis(90), cx).await;
                }
                self.in_window(cx, |window, cx| {
                    press(window, to, button, modifiers, false, cx);
                    held(window, Modifiers::default(), cx);
                    Ok(())
                })?;
            }
        }
        if recording {
            self.pause(BEAT, cx).await;
        } else {
            cx.background_executor()
                .timer(Duration::from_millis(30))
                .await;
        }
        Ok(String::new())
    }

    /// Where a target is, in the window's points.
    fn locate(&self, target: &Target, cx: &mut AsyncApp) -> Result<Point<Pixels>, String> {
        match target {
            Target::Point { x, y } => Ok(point(px(*x), px(*y))),
            Target::Id(id) => self.in_window(cx, |window, cx| {
                window.render_frame(cx);
                let found = window.find_all(ElementId::Name(id.clone().into()));
                one(found, &format!("#{id}"))
            }),
            Target::Label(label) => self.in_window(cx, |window, cx| {
                window.render_frame(cx);
                one(window.find_all_by_label(label), &format!("“{label}”"))
            }),
        }
    }

    /// Moves the pointer to `to`: at once, unless recording, when it glides there. The glide goes by the clock, so it
    /// takes as long however slowly frames are drawn.
    async fn glide(&self, to: Point<Pixels>, cx: &mut AsyncApp) -> Result<(), String> {
        let from = self.state.borrow().pointer;
        let glides = self.is_recording() && from.is_some_and(|from| from != to);
        let from = from.unwrap_or(to);
        let started = Instant::now();
        loop {
            let t = if glides {
                (started.elapsed().as_secs_f32() / GLIDE.as_secs_f32()).min(1.)
            } else {
                1.
            };
            let eased = ease(t);
            let at = if t >= 1. {
                to
            } else {
                point(
                    from.x + (to.x - from.x) * eased,
                    from.y + (to.y - from.y) * eased,
                )
            };
            self.state.borrow_mut().pointer = Some(at);
            self.in_window(cx, |window, cx| {
                let modifiers = window.modifiers();
                window.dispatch_event(
                    PlatformInput::MouseMove(MouseMoveEvent {
                        position: at,
                        pressed_button: None,
                        modifiers,
                    }),
                    cx,
                );
                window.render_frame(cx);
                Ok(())
            })?;
            if t >= 1. {
                return Ok(());
            }
            cx.background_executor().timer(FRAME).await;
        }
    }

    async fn shot(&self, path: &Path, cx: &mut AsyncApp) -> Answer {
        // A few frames first, for what takes one to lay out or load.
        self.pause(Duration::from_millis(100), cx).await;
        let image = self.in_window(cx, capture)?;
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
        }
        image
            .save(path)
            .map_err(|error| format!("couldn't save {}: {error}", path.display()))?;
        Ok(format!("{}×{}", image.width(), image.height()))
    }

    /// Saves frames to `folder`. A clean recording leaves the pointer and the keys' pill out of them and writes
    /// `events.json` at `stop` instead, for a video editor to draw; its frames count from 0, as its events do.
    fn record(self: &Rc<Self>, folder: &Path, fps: u32, clean: bool, cx: &mut AsyncApp) -> Answer {
        if self.is_recording() {
            return Err("already recording; `stop` first".into());
        }
        std::fs::create_dir_all(folder)
            .map_err(|error| format!("couldn't make {}: {error}", folder.display()))?;
        let window = self.window(cx)?;
        let (queue, frames_in) = mpsc::channel::<(u32, Arc<RgbaImage>)>();
        let frames_in = Arc::new(Mutex::new(frames_in));
        // Encoding a PNG takes longer than drawing one, so a few threads share it.
        let writers = (0..3)
            .map(|_| {
                let frames_in = frames_in.clone();
                let folder = folder.to_path_buf();
                std::thread::spawn(move || -> Result<(), String> {
                    loop {
                        let next = frames_in.lock().map_err(|_| "a writer panicked")?.recv();
                        let Ok((n, image)) = next else { return Ok(()) };
                        let path = folder.join(format!("{n:05}.png"));
                        image.save(&path).map_err(|error| {
                            format!("couldn't save {}: {error}", path.display())
                        })?;
                    }
                })
            })
            .collect();
        let frames = Arc::new(Mutex::new(Frames {
            sent: 0,
            origin: u32::from(!clean),
            events: clean.then(|| Events::new(fps)),
            writers,
            queue: Some(queue),
        }));
        let interval = Duration::from_secs_f64(1. / fps as f64);
        let task = cx.spawn({
            let driver = Rc::downgrade(self);
            let frames = frames.clone();
            async move |cx| {
                let started = Instant::now();
                loop {
                    let Some(driver) = driver.upgrade() else {
                        return;
                    };
                    let pointer = driver.state.borrow().pointer;
                    let drawing = Instant::now();
                    let image = cx
                        .update(|cx| window.update(cx, |_, window, cx| capture(window, cx)))
                        .ok()
                        .and_then(Result::ok);
                    let Some(mut image) = image else { return };
                    let (width, height) = window_size(window, cx);
                    let scale = image.width() as f32 / width;
                    if !clean {
                        driver
                            .state
                            .borrow()
                            .caption
                            .draw(&mut image, width, height, scale);
                    }
                    if let Some(pointer) = pointer.filter(|_| !clean) {
                        draw_pointer(
                            &mut image,
                            f32::from(pointer.x),
                            f32::from(pointer.y),
                            scale,
                        );
                    }
                    tracing::debug!("driver: a frame took {:?}", drawing.elapsed());
                    let image = Arc::new(image);
                    // A frame that took longer than the interval is shown for as long as it took, so the video
                    // keeps the app's own pace.
                    let due = (started.elapsed().as_secs_f64() / interval.as_secs_f64()) as u32 + 1;
                    {
                        let Ok(mut frames) = frames.lock() else {
                            return;
                        };
                        let Some(queue) = frames.queue.clone() else {
                            return;
                        };
                        while frames.sent < due {
                            frames.sent += 1;
                            let _ = queue.send((frames.sent - 1 + frames.origin, image.clone()));
                        }
                    }
                    drop(driver);
                    let next = interval.mul_f64(due as f64);
                    // Never no wait at all, or a recording that has fallen behind keeps the app to itself, and the
                    // script's own waits and glides never get their turn.
                    cx.background_executor()
                        .timer(
                            next.saturating_sub(started.elapsed())
                                .max(Duration::from_millis(4)),
                        )
                        .await;
                }
            }
        });
        self.state.borrow_mut().recording = Some(Recording {
            folder: folder.to_path_buf(),
            frames,
            task,
        });
        Ok(String::new())
    }

    fn stop(&self) -> Answer {
        let Some(recording) = self.state.borrow_mut().recording.take() else {
            return Err("not recording".into());
        };
        let Recording {
            frames,
            task,
            folder,
        } = recording;
        drop(task);
        let (sent, events, writers) = {
            let mut frames = frames.lock().map_err(|_| "the recording panicked")?;
            frames.queue = None;
            (
                frames.sent,
                frames.events.take(),
                std::mem::take(&mut frames.writers),
            )
        };
        for writer in writers {
            writer.join().map_err(|_| "a writer panicked")??;
        }
        if let Some(events) = events {
            let path = folder.join("events.json");
            std::fs::write(&path, events.json(sent))
                .map_err(|error| format!("couldn't write {}: {error}", path.display()))?;
        }
        Ok(sent.to_string())
    }

    fn windows(&self, cx: &mut AsyncApp) -> Answer {
        let current = self.window(cx).ok();
        let windows = cx.update(|cx| cx.windows());
        let mut lines = Vec::new();
        for (n, handle) in windows.into_iter().enumerate() {
            let size = cx.update(|cx| {
                handle.update(cx, |_, window, _| {
                    (
                        window.viewport_size(),
                        window.scale_factor(),
                        window.window_title(),
                    )
                })
            });
            let mark = if Some(handle) == current { '*' } else { ' ' };
            lines.push(match size {
                Ok((size, scale, title)) => format!(
                    "{mark} {n}  {}×{} @{scale}x  {title}",
                    f32::from(size.width),
                    f32::from(size.height)
                )
                .trim_end()
                .to_string(),
                Err(_) => format!("{mark} {n}  (closing)"),
            });
        }
        Ok(lines.join("\n"))
    }

    fn elements(&self, cx: &mut AsyncApp) -> Answer {
        self.in_window(cx, |window, cx| {
            window.render_frame(cx);
            let lines: Vec<String> = window
                .elements()
                .iter()
                .map(|element| {
                    let id = element
                        .path()
                        .last()
                        .map(|id| format!("#{id}"))
                        .unwrap_or_default();
                    let bounds = element.bounds();
                    let mut line = format!(
                        "{id}  {:.0},{:.0} {:.0}×{:.0}",
                        f32::from(bounds.origin.x),
                        f32::from(bounds.origin.y),
                        f32::from(bounds.size.width),
                        f32::from(bounds.size.height)
                    );
                    if let Some(role) = element.role() {
                        line.push_str(&format!("  {role:?}"));
                    }
                    if let Some(label) = element.label() {
                        line.push_str(&format!("  “{label}”"));
                    }
                    if let Some(value) = element.value() {
                        line.push_str(&format!("  = “{value}”"));
                    }
                    if element.focused() == Some(true) {
                        line.push_str("  focused");
                    }
                    if element.disabled() == Some(true) {
                        line.push_str("  disabled");
                    }
                    if !element.visible() {
                        line.push_str("  hidden");
                    }
                    line
                })
                .collect();
            Ok(lines.join("\n"))
        })
    }
}

fn append(file: &Path, line: &str) -> Result<(), String> {
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .and_then(|mut file| writeln!(file, "{line}"))
        .map_err(|error| format!("couldn't add to {}: {error}", file.display()))
}

fn keystroke(text: &str) -> Result<Keystroke, String> {
    Keystroke::parse_with_os(text, OperatingSystem::Mac)
        .map_err(|error| format!("`{text}`: {error}"))
}

/// The keystroke that types `character`, as the kit's `input` makes it.
fn typed(character: char) -> Result<Keystroke, String> {
    let key = match character {
        ' ' => "space".to_string(),
        '\n' => "enter".to_string(),
        '\t' => "tab".to_string(),
        c => c.to_string(),
    };
    let mut keystroke = keystroke(&key)?;
    keystroke.key_char = Some(character.to_string());
    Ok(keystroke)
}

/// The one element a target names; none, or several, says which were there to choose from.
fn one(mut found: Vec<test::ElementSnapshot>, what: &str) -> Result<Point<Pixels>, String> {
    match found.len() {
        0 => Err(format!(
            "nothing in the window is {what}; `elements` lists what it observes"
        )),
        1 => Ok(found.remove(0).bounds().center()),
        n => Err(format!(
            "{n} elements are {what}: {}",
            found
                .iter()
                .map(|e| format!("{:?}", e.path()))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// Scrolls what's at `position` by `dy` points, down when it's positive, as a trackpad would.
fn scroll(window: &mut Window, position: Point<Pixels>, dy: f32, cx: &mut App) {
    // The pointer is already there, and laid out, so what's under it takes the scroll.
    window.render_frame(cx);
    window.dispatch_event(
        PlatformInput::Scroll(ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(0.), px(-dy))),
            modifiers: window.modifiers(),
            touch_phase: TouchPhase::Moved,
            source: ScrollSource::default(),
        }),
        cx,
    );
    window.render_frame(cx);
}

fn held(window: &mut Window, modifiers: Modifiers, cx: &mut App) {
    if window.modifiers() != modifiers {
        let capslock = window.capslock();
        window.dispatch_event(
            PlatformInput::ModifiersChanged(ModifiersChangedEvent {
                modifiers,
                capslock,
            }),
            cx,
        );
    }
}

fn press(
    window: &mut Window,
    position: Point<Pixels>,
    button: MouseButton,
    modifiers: Modifiers,
    down: bool,
    cx: &mut App,
) {
    let event = if down {
        PlatformInput::MouseDown(MouseDownEvent {
            button,
            position,
            modifiers,
            click_count: 1,
            first_mouse: false,
        })
    } else {
        PlatformInput::MouseUp(MouseUpEvent {
            button,
            position,
            modifiers,
            click_count: 1,
        })
    };
    window.dispatch_event(event, cx);
    window.render_frame(cx);
}

/// Draws every window, since hidden ones don't draw on their own.
fn redraw(cx: &mut AsyncApp) {
    cx.update(|cx| {
        for handle in cx.windows() {
            let _ = handle.update(cx, |_, window, cx| window.render_frame(cx));
        }
    });
}

fn capture(window: &mut Window, cx: &mut App) -> Result<RgbaImage, String> {
    window.render_frame(cx);
    window
        .render_to_image()
        .map_err(|error| format!("couldn't draw the window: {error:#}"))
}

/// The window's size in points.
fn window_size(window: AnyWindowHandle, cx: &mut AsyncApp) -> (f32, f32) {
    let size = cx
        .update(|cx| window.update(cx, |_, window, _| window.viewport_size()))
        .unwrap_or(size(px(1.), px(1.)));
    (
        f32::from(size.width).max(1.),
        f32::from(size.height).max(1.),
    )
}

/// Slow at either end, as a hand moving a mouse is.
fn ease(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}

/// The arrow, in points from its tip, as macOS draws it.
const ARROW: [(f32, f32); 7] = [
    (0., 0.),
    (0., 16.),
    (4., 12.4),
    (6.9, 19.),
    (9.3, 18.),
    (6.5, 11.6),
    (11.6, 11.6),
];

/// Draws a pointer with its tip at `x`, `y` in points, onto a frame at `scale` pixels a point: black, with a white
/// edge so it shows on a dark window as well as a light one.
fn draw_pointer(image: &mut RgbaImage, x: f32, y: f32, scale: f32) {
    let edge = 1.1;
    let (width, height) = (image.width() as i64, image.height() as i64);
    let left = ((x - edge - 1.) * scale).floor() as i64;
    let top = ((y - edge - 1.) * scale).floor() as i64;
    let right = ((x + 11.6 + edge + 1.) * scale).ceil() as i64;
    let bottom = ((y + 19. + edge + 1.) * scale).ceil() as i64;
    const SAMPLES: usize = 4;
    for py in top.max(0)..bottom.min(height) {
        for px in left.max(0)..right.min(width) {
            let (mut white, mut black) = (0usize, 0usize);
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    // Each sample, in points from the tip.
                    let ax = (px as f32 + (sx as f32 + 0.5) / SAMPLES as f32) / scale - x;
                    let ay = (py as f32 + (sy as f32 + 0.5) / SAMPLES as f32) / scale - y;
                    let inside = is_inside(ax, ay);
                    let distance = distance_to_edge(ax, ay);
                    if inside && distance > 0.55 {
                        black += 1;
                    } else if inside || distance <= edge {
                        white += 1;
                    }
                }
            }
            if white + black == 0 {
                continue;
            }
            let all = (SAMPLES * SAMPLES) as f32;
            let pixel = image.get_pixel_mut(px as u32, py as u32);
            for channel in 0..3 {
                let under = pixel[channel] as f32;
                let over =
                    (white as f32 * 255.) / all + under * (1. - (white + black) as f32 / all);
                pixel[channel] = over.round().clamp(0., 255.) as u8;
            }
            pixel[3] = 255;
        }
    }
}

fn is_inside(x: f32, y: f32) -> bool {
    // Each side, from a corner to the one before it, crossed by a ray going right from the point an odd number of
    // times when the point is inside.
    let before = ARROW.iter().cycle().skip(ARROW.len() - 1);
    ARROW
        .iter()
        .zip(before)
        .filter(|&(&(xi, yi), &(xj, yj))| {
            (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi
        })
        .count()
        % 2
        == 1
}

fn distance_to_edge(x: f32, y: f32) -> f32 {
    let mut nearest = f32::MAX;
    for (&(ax, ay), &(bx, by)) in ARROW.iter().zip(ARROW.iter().cycle().skip(1)) {
        let (dx, dy) = (bx - ax, by - ay);
        let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
        let (cx, cy) = (ax + t * dx - x, ay + t * dy - y);
        nearest = nearest.min((cx * cx + cy * cy).sqrt());
    }
    nearest
}

#[cfg(test)]
mod tests {
    use super::{RgbaImage, draw_pointer, ease};

    fn grey() -> RgbaImage {
        RgbaImage::from_pixel(80, 80, image::Rgba([128, 128, 128, 255]))
    }

    #[test]
    fn the_pointer_is_black_inside_and_white_at_its_edge() {
        let mut image = grey();
        draw_pointer(&mut image, 10., 10., 2.);
        // Well inside the arrow, a few points below its tip.
        assert_eq!(image.get_pixel(24, 40)[0], 0);
        // Just left of its left side.
        assert!(
            image.get_pixel(19, 40)[0] > 200,
            "{:?}",
            image.get_pixel(19, 40)
        );
    }

    #[test]
    fn the_pointer_leaves_the_rest_of_the_frame_alone() {
        let mut image = grey();
        draw_pointer(&mut image, 10., 10., 2.);
        assert_eq!(image.get_pixel(70, 5)[0], 128);
        assert_eq!(image.get_pixel(2, 75)[0], 128);
    }

    #[test]
    fn a_pointer_partly_off_the_frame_draws_what_fits() {
        let mut image = grey();
        draw_pointer(&mut image, 75., 75., 2.);
        draw_pointer(&mut image, -5., -5., 2.);
    }

    #[test]
    fn a_glide_starts_and_ends_slowly() {
        assert_eq!(ease(0.), 0.);
        assert_eq!(ease(1.), 1.);
        assert!(ease(0.1) < 0.1 && ease(0.9) > 0.9);
    }
}
