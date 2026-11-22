//! `typecase-drive`: sends commands to an app built with Typecase's `driver` feature, runs scripts of them, and
//! records a script as a GIF or MP4.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Duration;

const USAGE: &str = "\
usage: typecase-drive [--socket PATH] [--wait SECONDS] <command>
       typecase-drive [--socket PATH] [--wait SECONDS] run <script>
       typecase-drive [--socket PATH] [--wait SECONDS] demo <script> <out.gif|out.mp4> [--fps N] [--keep-frames]
       typecase-drive [--socket PATH] [--wait SECONDS] demo <script> <folder> --events [--fps N]

The socket is --socket, or else $TYPECASE_DRIVER_SOCKET. --wait waits that long for the app to answer first.
A script is one command a line; `#` starts a comment. `typecase-drive help` asks the app what it answers to.
A demo records the script and makes the frames a video with ffmpeg (and a GIF with gifski, if it's installed).
With --events a demo makes no video: it saves clean frames (no pointer or key pill drawn in, 00000.png on) to the
folder with an events.json of what was done on which frame, for a video editor to draw those over, as demoreel does.";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("typecase-drive: {why}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut socket = std::env::var_os("TYPECASE_DRIVER_SOCKET").map(PathBuf::from);
    let mut wait = None;
    let mut fps = typecase_drive::FPS;
    let mut keep_frames = false;
    let mut events = false;
    let mut words = Vec::new();
    let mut rest = args.drain(..);
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            "--socket" => socket = Some(rest.next().ok_or("--socket needs a path")?.into()),
            "--wait" => {
                let seconds: f64 = rest
                    .next()
                    .and_then(|s| s.parse().ok())
                    .ok_or("--wait needs a number of seconds")?;
                wait = Some(Duration::from_secs_f64(seconds));
            }
            "--fps" => {
                fps = rest
                    .next()
                    .and_then(|s| s.parse().ok())
                    .ok_or("--fps needs a number")?;
            }
            "--keep-frames" => keep_frames = true,
            "--events" => events = true,
            _ => words.push(arg),
        }
    }
    let socket = socket.ok_or("no socket: pass --socket or set TYPECASE_DRIVER_SOCKET")?;
    if let Some(limit) = wait {
        typecase_drive::wait_for(&socket, limit)?;
    }
    match words.first().map(String::as_str) {
        None => Err(USAGE.into()),
        Some("run") => {
            let [_, script] = &words[..] else {
                return Err("usage: typecase-drive run <script>".into());
            };
            run_script(&socket, &read(script)?)
        }
        Some("demo") => {
            let [_, script, out] = &words[..] else {
                return Err(
                    "usage: typecase-drive demo <script> <out.gif|out.mp4>, or <script> <folder> --events"
                        .into(),
                );
            };
            if events {
                return demo_events(&socket, &read(script)?, Path::new(out), fps);
            }
            demo(&socket, &read(script)?, Path::new(out), fps, keep_frames)
        }
        Some(first) => {
            let mut line = words.join(" ");
            // `--events` is read above, for `demo`, but `record <folder> --events` is the app's to read.
            if first == "record" && events {
                line.push_str(" --events");
            }
            let reply = typecase_drive::send(&socket, &line)?;
            if !reply.is_empty() {
                println!("{reply}");
            }
            Ok(())
        }
    }
}

fn read(script: &str) -> Result<String, String> {
    std::fs::read_to_string(script).map_err(|error| format!("couldn't read {script}: {error}"))
}

fn run_script(socket: &Path, script: &str) -> Result<(), String> {
    for line in typecase_drive::script(script) {
        let reply = typecase_drive::send(socket, line).map_err(|why| format!("`{line}`: {why}"))?;
        if !reply.is_empty() {
            println!("{reply}");
        }
    }
    Ok(())
}

fn demo(
    socket: &Path,
    script: &str,
    out: &Path,
    fps: u32,
    keep_frames: bool,
) -> Result<(), String> {
    let kind = out
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    if !matches!(kind.as_deref(), Some("gif" | "mp4")) {
        return Err(format!("{}: a demo is a .gif or an .mp4", out.display()));
    }
    let frames = std::env::temp_dir().join(format!("typecase-drive-{}", std::process::id()));
    std::fs::create_dir_all(&frames)
        .map_err(|error| format!("couldn't make {}: {error}", frames.display()))?;
    typecase_drive::send(socket, &format!("record {} {fps}", frames.display()))?;
    let ran = run_script(socket, script);
    // The recording stops even when a line failed, so the app isn't left saving frames.
    let stopped = typecase_drive::send(socket, "stop");
    ran?;
    let count = stopped?;
    eprintln!("{count} frames in {}", frames.display());
    let encoded = encode(&frames, out, fps, kind.as_deref() == Some("gif"));
    if !keep_frames && encoded.is_ok() {
        let _ = std::fs::remove_dir_all(&frames);
    }
    encoded?;
    eprintln!("wrote {}", out.display());
    Ok(())
}

/// Records the script to `folder` as clean frames and an `events.json`, and leaves the video to the editor.
fn demo_events(socket: &Path, script: &str, folder: &Path, fps: u32) -> Result<(), String> {
    std::fs::create_dir_all(folder)
        .map_err(|error| format!("couldn't make {}: {error}", folder.display()))?;
    // The app writes there, and may not share this process's working directory.
    let folder = std::fs::canonicalize(folder)
        .map_err(|error| format!("couldn't find {}: {error}", folder.display()))?;
    typecase_drive::send(
        socket,
        &format!("record {} {fps} --events", folder.display()),
    )?;
    let ran = run_script(socket, script);
    let stopped = typecase_drive::send(socket, "stop");
    ran?;
    eprintln!("{} frames in {}", stopped?, folder.display());
    eprintln!("wrote {}", folder.join("events.json").display());
    Ok(())
}

/// Makes the frames a video. An MP4 keeps the window's own scale; a GIF is at half of it, since a 2x GIF is
/// several times the size for little a reader can see.
fn encode(frames: &Path, out: &Path, fps: u32, gif: bool) -> Result<(), String> {
    let pattern = frames.join("%05d.png");
    let fps = fps.to_string();
    if gif {
        if let Some(width) = gifski_width(frames) {
            let mut pngs: Vec<_> = std::fs::read_dir(frames)
                .map_err(|error| error.to_string())?
                .filter_map(|entry| entry.ok().map(|e| e.path()))
                .filter(|path| path.extension().is_some_and(|e| e == "png"))
                .collect();
            pngs.sort();
            return tool(
                Command::new("gifski")
                    .args([
                        "--quiet",
                        "--fps",
                        &fps,
                        "--width",
                        &width.to_string(),
                        "-o",
                    ])
                    .arg(out)
                    .args(&pngs),
            );
        }
        return tool(
            Command::new("ffmpeg")
                .args(["-y", "-loglevel", "error", "-framerate", &fps, "-i"])
                .arg(&pattern)
                .args([
                    "-vf",
                    "scale=iw/2:-1:flags=lanczos,split[a][b];[a]palettegen=stats_mode=diff[p];\
                     [b][p]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle",
                ])
                .arg(out),
        );
    }
    tool(
        Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-framerate", &fps, "-i"])
            .arg(&pattern)
            // H.264 wants even sides.
            .args(["-vf", "pad=ceil(iw/2)*2:ceil(ih/2)*2", "-c:v", "libx264"])
            .args(["-pix_fmt", "yuv420p", "-movflags", "+faststart"])
            .arg(out),
    )
}

/// Half the width of the first frame, when gifski is installed to make the GIF with.
fn gifski_width(frames: &Path) -> Option<u32> {
    Command::new("gifski").arg("--version").output().ok()?;
    let first = std::fs::read(frames.join("00001.png")).ok()?;
    // A PNG's width is the four bytes after its signature and the IHDR chunk's length and name.
    let width = u32::from_be_bytes(first.get(16..20)?.try_into().ok()?);
    Some((width / 2).max(1))
}

fn tool(command: &mut Command) -> Result<(), String> {
    let name = command.get_program().to_string_lossy().into_owned();
    let status = command
        .status()
        .map_err(|error| format!("couldn't run {name}: {error}; is it installed?"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{name} failed ({status})"))
    }
}
