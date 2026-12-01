//! Plays one or two files through the default output device and prints engine events.
//!
//! `cargo run -p attic-audio --example play -- FILE [NEXT_FILE] [--crossfade-ms N]`

use std::{env, path::PathBuf, thread, time::Duration};

use attic_audio::{
    Engine, EngineCommand, EngineEvent, NextSong, SongSource, TransitionPlan, decode::Decoder,
};

fn main() -> Result<(), String> {
    let mut files = Vec::new();
    let mut crossfade_ms = 0_i64;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--crossfade-ms" {
            crossfade_ms = args
                .next()
                .ok_or("--crossfade-ms needs a number")?
                .parse::<i64>()
                .map_err(|err| format!("bad --crossfade-ms: {err}"))?;
        } else {
            files.push(PathBuf::from(arg));
        }
    }
    if files.is_empty() || files.len() > 2 {
        return Err("usage: play FILE [NEXT_FILE] [--crossfade-ms N]".to_owned());
    }

    let source = |path: &PathBuf| -> Result<SongSource, String> {
        let duration = Decoder::open(path)
            .map_err(|err| err.to_string())?
            .duration_ms();
        Ok(SongSource {
            key: path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("song")
                .to_owned(),
            path: path.clone(),
            duration_ms: duration,
            gain_db: 0.0,
            eq_gains_db: None,
        })
    };

    let first = source(&files[0])?;
    let engine = Engine::start();
    engine.send(EngineCommand::Load {
        song: first.clone(),
        start_ms: 0,
        play: true,
    });
    if let Some(next) = files.get(1) {
        let transition = (crossfade_ms > 0).then(|| TransitionPlan {
            start_in_current_ms: (first.duration_ms - crossfade_ms).max(0),
            overlap_ms: crossfade_ms,
            start_in_next_ms: 0,
        });
        engine.send(EngineCommand::SetNext(Some(NextSong {
            song: source(next)?,
            transition,
        })));
    }

    let has_next = files.len() == 2;
    loop {
        match engine.events().recv_timeout(Duration::from_secs(5)) {
            Ok(event) => {
                println!("{event:?}");
                match event {
                    EngineEvent::Ended { .. } => break,
                    EngineEvent::Error { .. } if !has_next => break,
                    _ => {}
                }
            }
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                eprintln!("no engine events for five seconds; stopping");
                engine.send(EngineCommand::Stop);
                break;
            }
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
        }
    }
    thread::sleep(Duration::from_millis(50));
    Ok(())
}
