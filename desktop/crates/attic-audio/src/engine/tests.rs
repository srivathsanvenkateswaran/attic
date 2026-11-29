//! Offline tests: the mixer is driven directly, with no audio device.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use parking_lot::Mutex as LotMutex;

use crate::{
    decode::Decoder,
    effect::EffectParam,
    engine::{
        EffectFactory, EngineCommand, EngineEvent, FadeCurve, NextSong, SongSource, TransitionPlan,
        apply_output_change,
        mixer::{self, Mixer},
    },
    output::{OutputChange, OutputFormat},
};

const RATE: u32 = 48_000;
const CHANNELS: usize = 2;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/audio")).join(name)
}

fn song(name: &str) -> SongSource {
    SongSource {
        key: name.to_owned(),
        path: fixture(name),
        duration_ms: 200,
        gain_db: 0.0,
        eq_gains_db: None,
    }
}

fn mixer() -> Mixer {
    let factory = Arc::new(|_: &SongSource| Vec::new());
    Mixer::new(RATE, CHANNELS, factory, mixer::default_fade_curve())
}

fn render(mixer: &mut Mixer, frames: usize, events: &mut Vec<EngineEvent>) -> Vec<f32> {
    let mut out = vec![0.0; frames * CHANNELS];
    for block in out.chunks_mut(512 * CHANNELS) {
        mixer.render_into(block, events);
    }
    out
}

fn events_of_type<T>(events: &[EngineEvent], f: impl Fn(&EngineEvent) -> Option<T>) -> Vec<T> {
    events.iter().filter_map(f).collect()
}

#[test]
fn decodes_all_the_required_formats() {
    for name in [
        "tone.mp3",
        "tone.m4a",
        "tone-alac.m4a",
        "tone.flac",
        "tone.ogg",
        "join-a.wav",
        "tone.aiff",
    ] {
        let mut decoder =
            Decoder::open(&fixture(name)).unwrap_or_else(|err| panic!("{name}: {err}"));
        assert_eq!(decoder.sample_rate(), 48_000, "{name} sample rate");
        assert_eq!(decoder.channels(), 2, "{name} channels");
        let samples = decoder.read(4096, 2).unwrap().to_vec();
        assert!(samples.len() > 1000, "{name} decoded no audio");
        assert!(
            samples.iter().any(|s| s.abs() > 0.01),
            "{name} decoded silence"
        );
    }
}

#[test]
fn decodes_opus() {
    for (name, channels) in [
        ("tone.opus", 2),
        ("tone-mono.opus", 1),
        ("tone-stereo.opus", 2),
    ] {
        let mut decoder =
            Decoder::open(&fixture(name)).unwrap_or_else(|err| panic!("{name}: {err}"));
        assert_eq!(decoder.sample_rate(), 48_000, "{name} sample rate");
        assert_eq!(decoder.channels(), channels, "{name} channels");
        let samples = decoder.read(4096, channels).unwrap().to_vec();
        assert!(samples.len() > 1000, "{name} decoded no audio");
        assert!(
            samples.iter().any(|s| s.abs() > 0.01),
            "{name} decoded silence"
        );
    }
}

#[test]
fn seeks_in_opus() {
    // libopus rebuilds its prediction state after a reset, so let it settle before comparing.
    let target: usize = 8640;
    let warmup: usize = 9600;
    let mut decoder = Decoder::open(&fixture("tone-long-stereo.opus")).unwrap();
    decoder.seek(target as u64, 2).unwrap();
    decoder.read(warmup, 2).unwrap();
    let seeked = decoder.read(960, 2).unwrap().to_vec();

    let mut reference = Decoder::open(&fixture("tone-long-stereo.opus")).unwrap();
    let all = reference.read(target + warmup + 960, 2).unwrap().to_vec();
    let expected = &all[(target + warmup) * 2..];
    let signal: f64 = expected.iter().map(|s| f64::from(*s) * f64::from(*s)).sum();
    let noise: f64 = seeked
        .iter()
        .zip(expected)
        .map(|(a, e)| {
            let d = f64::from(*a) - f64::from(*e);
            d * d
        })
        .sum();
    let snr = 10.0 * (signal / noise).log10();
    println!("engine seek: {snr:.2} dB SNR");
    assert!(snr > 40.0, "engine seek: {snr:.2} dB SNR");
}

#[test]
fn seek_lands_on_the_exact_frame() {
    let target: usize = 4800;
    let mut decoder = Decoder::open(&fixture("join-b.wav")).unwrap();
    decoder.seek(target as u64, 2).unwrap();
    let seeked = decoder.read(512, 2).unwrap().to_vec();

    let mut reference = Decoder::open(&fixture("join-b.wav")).unwrap();
    let all = reference.read(target + 512, 2).unwrap().to_vec();
    assert_eq!(seeked, all[target * 2..(target + 512) * 2]);
}

#[test]
fn gapless_join_keeps_the_sine_phase() {
    let mut events = Vec::new();
    let mut mixer = mixer();
    mixer.command(
        EngineCommand::Load {
            song: song("join-a.wav"),
            start_ms: 0,
            play: true,
        },
        &mut events,
    );
    mixer.command(
        EngineCommand::SetNext(Some(NextSong {
            song: song("join-b.wav"),
            transition: None,
        })),
        &mut events,
    );
    let rendered = render(&mut mixer, 19_200, &mut events);

    let mut expected = Vec::new();
    for name in ["join-a.wav", "join-b.wav"] {
        let mut decoder = Decoder::open(&fixture(name)).unwrap();
        expected.extend_from_slice(decoder.read(9600, 2).unwrap());
    }
    let advanced = events_of_type(&events, |e| match e {
        EngineEvent::Advanced { to_key, .. } => Some(to_key.clone()),
        _ => None,
    });
    assert_eq!(advanced, vec!["join-b.wav"]);
    for frame in 0..19_200 {
        assert!(
            (rendered[frame * 2] - expected[frame * 2]).abs() < 1e-6,
            "gap at frame {frame}: {} vs {}",
            rendered[frame * 2],
            expected[frame * 2]
        );
    }
}

#[test]
fn crossfade_follows_the_equal_power_curve() {
    let reference_a = {
        let mut events = Vec::new();
        let mut mixer = mixer();
        mixer.command(
            EngineCommand::Load {
                song: song("join-a.wav"),
                start_ms: 0,
                play: true,
            },
            &mut events,
        );
        render(&mut mixer, 9_600, &mut events)
    };
    let reference_b = {
        let mut events = Vec::new();
        let mut mixer = mixer();
        mixer.command(
            EngineCommand::Load {
                song: song("join-b.wav"),
                start_ms: 0,
                play: true,
            },
            &mut events,
        );
        render(&mut mixer, 9_600, &mut events)
    };

    let mut events = Vec::new();
    let mut mixer = mixer();
    mixer.command(
        EngineCommand::Load {
            song: song("join-a.wav"),
            start_ms: 0,
            play: true,
        },
        &mut events,
    );
    mixer.command(
        EngineCommand::SetNext(Some(NextSong {
            song: song("join-b.wav"),
            transition: Some(TransitionPlan {
                start_in_current_ms: 100,
                overlap_ms: 100,
                start_in_next_ms: 0,
            }),
        })),
        &mut events,
    );
    let rendered = render(&mut mixer, 15_000, &mut events);

    for offset in 0..4_800 {
        let frame = 4_800 + offset;
        let progress = offset as f32 / 4_800.0;
        let angle = progress * std::f32::consts::FRAC_PI_2;
        let expected = reference_a[frame * 2] * angle.cos() + reference_b[offset * 2] * angle.sin();
        assert!(
            (rendered[frame * 2] - expected).abs() < 1e-4,
            "fade at frame {frame}: {} vs {}",
            rendered[frame * 2],
            expected
        );
    }
    let advanced = events_of_type(&events, |e| match e {
        EngineEvent::Advanced { listened_ms, .. } => Some(*listened_ms),
        _ => None,
    });
    assert_eq!(advanced, vec![100]);
    assert!(!mixer.state().in_transition);
}

#[test]
fn a_replaced_fade_curve_is_used() {
    let mut events = Vec::new();
    let factory: EffectFactory = Arc::new(|_: &SongSource| Vec::new());
    let curve: FadeCurve = Arc::new(|_: f32| (0.0, 1.0));
    let mut mixer = Mixer::new(RATE, CHANNELS, factory, Arc::new(LotMutex::new(curve)));
    mixer.command(
        EngineCommand::Load {
            song: song("join-a.wav"),
            start_ms: 0,
            play: true,
        },
        &mut events,
    );
    mixer.command(
        EngineCommand::SetNext(Some(NextSong {
            song: song("join-b.wav"),
            transition: Some(TransitionPlan {
                start_in_current_ms: 0,
                overlap_ms: 100,
                start_in_next_ms: 0,
            }),
        })),
        &mut events,
    );
    let rendered = render(&mut mixer, 4_800, &mut events);
    let mut reference = Decoder::open(&fixture("join-b.wav")).unwrap();
    let expected = reference.read(4_800, 2).unwrap().to_vec();
    for (i, (got, want)) in rendered.iter().zip(expected.iter()).enumerate() {
        assert!(
            (got - want).abs() < 1e-6,
            "frame sample {i}: {got} vs {want}"
        );
    }
}

#[test]
fn seek_and_pause_ramp_without_clicks() {
    let mut events = Vec::new();
    let mut mixer = mixer();
    mixer.command(
        EngineCommand::Load {
            song: song("join-a.wav"),
            start_ms: 0,
            play: true,
        },
        &mut events,
    );
    let first = render(&mut mixer, 2_000, &mut events);
    assert!(first.iter().any(|s| s.abs() > 0.01));

    mixer.command(EngineCommand::Seek(100), &mut events);
    let after_seek = render(&mut mixer, 520, &mut events);
    let max_step = after_seek
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0_f32, f32::max);
    assert!(max_step < 0.1, "seek click: {max_step}");
    assert!((mixer.state().position_ms - 100).abs() <= 2);

    mixer.command(EngineCommand::Pause, &mut events);
    assert!(!mixer.state().playing);
    let paused = render(&mut mixer, 2_000, &mut events);
    assert!(
        paused[600 * CHANNELS..].iter().all(|s| s.abs() < 1e-4),
        "pause did not reach silence"
    );

    mixer.command(EngineCommand::Play, &mut events);
    let resumed = render(&mut mixer, 2_000, &mut events);
    assert!(resumed.iter().any(|s| s.abs() > 0.01));
    assert!(mixer.state().playing);
}

#[test]
fn advanced_ended_and_error_events_are_sent() {
    let mut events = Vec::new();
    let mut mixer = mixer();
    let mut missing = song("does-not-exist.wav");
    missing.key = "missing".to_owned();
    mixer.command(
        EngineCommand::Load {
            song: missing,
            start_ms: 0,
            play: true,
        },
        &mut events,
    );
    let errors = events_of_type(&events, |e| match e {
        EngineEvent::Error { key, .. } => Some(key.clone()),
        _ => None,
    });
    assert_eq!(errors, vec!["missing"]);

    mixer.command(
        EngineCommand::SetNext(Some(NextSong {
            song: song("join-a.wav"),
            transition: None,
        })),
        &mut events,
    );
    render(&mut mixer, 21_000, &mut events);
    let advanced = events_of_type(&events, |e| match e {
        EngineEvent::Advanced {
            from_key, to_key, ..
        } => Some((from_key.clone(), to_key.clone())),
        _ => None,
    });
    assert_eq!(advanced, vec![(String::new(), "join-a.wav".to_owned())]);
    let ended = events_of_type(&events, |e| match e {
        EngineEvent::Ended { key, .. } => Some(key.clone()),
        _ => None,
    });
    assert_eq!(ended, vec!["join-a.wav"]);
}

#[test]
fn a_bad_next_song_does_not_stop_the_current_one() {
    let mut events = Vec::new();
    let mut mixer = mixer();
    mixer.command(
        EngineCommand::Load {
            song: song("join-a.wav"),
            start_ms: 0,
            play: true,
        },
        &mut events,
    );
    mixer.command(
        EngineCommand::SetNext(Some(NextSong {
            song: song("does-not-exist.wav"),
            transition: None,
        })),
        &mut events,
    );
    let errors = events_of_type(&events, |e| {
        matches!(e, EngineEvent::Error { .. }).then_some(())
    });
    assert_eq!(errors.len(), 1);
    render(&mut mixer, 10_000, &mut events);
    let ended = events_of_type(&events, |e| {
        matches!(e, EngineEvent::Ended { .. }).then_some(())
    });
    assert_eq!(ended.len(), 1);
}

#[test]
fn setting_changes_reach_only_the_named_voice() {
    #[derive(Clone)]
    struct Recorder {
        id: String,
        log: Arc<Mutex<Vec<(String, EffectParam)>>>,
    }
    impl crate::AudioEffect for Recorder {
        fn configure(&mut self, _sample_rate: u32, _channels: usize) {}
        fn process(&mut self, _frames: &mut [f32]) {}
        fn reset(&mut self) {}
        fn set_param(&mut self, param: &EffectParam) {
            self.log
                .lock()
                .unwrap()
                .push((self.id.clone(), param.clone()));
        }
    }
    let log = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&log);
    let factory: EffectFactory = Arc::new(move |song: &SongSource| {
        vec![Box::new(Recorder {
            id: song.key.clone(),
            log: Arc::clone(&captured),
        }) as Box<dyn crate::AudioEffect>]
    });
    let mut events = Vec::new();
    let mut mixer = Mixer::new(RATE, CHANNELS, factory, mixer::default_fade_curve());
    mixer.command(
        EngineCommand::Load {
            song: song("join-a.wav"),
            start_ms: 0,
            play: true,
        },
        &mut events,
    );
    mixer.command(
        EngineCommand::SetNext(Some(NextSong {
            song: song("join-b.wav"),
            transition: Some(TransitionPlan {
                start_in_current_ms: 100,
                overlap_ms: 100,
                start_in_next_ms: 0,
            }),
        })),
        &mut events,
    );
    mixer.command(
        EngineCommand::SetEq {
            key: "join-a.wav".to_owned(),
            gains_db: Some(vec![1.0; 10]),
        },
        &mut events,
    );
    mixer.command(
        EngineCommand::SetGain {
            key: "join-b.wav".to_owned(),
            gain_db: -3.0,
        },
        &mut events,
    );
    render(&mut mixer, 5_000, &mut events);
    let log = log.lock().unwrap();
    assert!(
        log.iter()
            .any(|(id, p)| id == "join-a.wav" && matches!(p, EffectParam::EqGains(_)))
    );
    assert!(
        log.iter()
            .any(|(id, p)| id == "join-b.wav" && matches!(p, EffectParam::GainDb(-3.0)))
    );
    assert!(
        !log.iter()
            .any(|(id, p)| id == "join-b.wav" && matches!(p, EffectParam::EqGains(_)))
    );
    assert!(
        !log.iter()
            .any(|(id, p)| id == "join-a.wav" && matches!(p, EffectParam::GainDb(_)))
    );
}

#[test]
fn resamples_44_1k_to_48k() {
    let mut events = Vec::new();
    let mut mixer = mixer();
    mixer.command(
        EngineCommand::Load {
            song: song("tone-44k.wav"),
            start_ms: 0,
            play: true,
        },
        &mut events,
    );
    let rendered = render(&mut mixer, 9_600, &mut events);
    // Skip the resampler's startup: 7,200 interleaved samples are 0.075 s at 48 kHz.
    let steady = &rendered[2_400..9_600];
    let crossings = steady
        .as_chunks::<2>()
        .0
        .iter()
        .map(|frame| frame[0])
        .collect::<Vec<_>>()
        .windows(2)
        .filter(|pair| pair[0].signum() != pair[1].signum())
        .count();
    // 660 Hz gives 2 * 660 * 0.075 = 99 zero crossings.
    assert!((crossings as i32 - 99).abs() < 10, "crossings: {crossings}");
    assert!(
        steady.iter().any(|s| s.abs() > 0.05),
        "resampled audio is silent"
    );
}

#[test]
fn output_loss_pauses_and_keeps_the_position() {
    let mut events = Vec::new();
    let mut sink = mixer();
    sink.command(
        EngineCommand::Load {
            song: song("join-a.wav"),
            start_ms: 0,
            play: true,
        },
        &mut events,
    );
    render(&mut sink, 2_400, &mut events);
    let before = sink.state();
    assert!(before.playing);
    assert!(before.position_ms > 0);

    let (ring, _consumer) = rtrb::RingBuffer::new(65_536);
    let mut producer = None;
    let mut block = vec![0.0; 512 * CHANNELS];
    let format = OutputFormat {
        sample_rate: RATE,
        channels: CHANNELS,
    };
    let reaction = apply_output_change(
        &mut sink,
        OutputChange::ReopenedPaused(format, ring, "unplugged".to_owned()),
        &mut producer,
        &mut block,
        &mut events,
    );
    assert!(reaction.state_due);
    assert!(!reaction.close_output);

    let after = sink.state();
    assert!(!after.playing);
    assert_eq!(after.key, before.key);
    assert_eq!(after.position_ms, before.position_ms);
    assert!(producer.is_some());
    let lost = events_of_type(&events, |event| match event {
        EngineEvent::OutputLost { reason } => Some(reason.clone()),
        _ => None,
    });
    assert_eq!(lost, vec!["unplugged"]);

    let paused = render(&mut sink, 2_000, &mut events);
    assert!(
        paused[600 * CHANNELS..].iter().all(|s| s.abs() < 1e-4),
        "output loss did not reach silence"
    );
    assert!(!sink.state().playing);
}

#[test]
fn a_new_device_keeps_playing_but_a_lost_stream_pauses() {
    let mut events = Vec::new();
    let mut sink = mixer();
    sink.command(
        EngineCommand::Load {
            song: song("join-a.wav"),
            start_ms: 0,
            play: true,
        },
        &mut events,
    );
    render(&mut sink, 2_400, &mut events);
    let format = OutputFormat {
        sample_rate: RATE,
        channels: CHANNELS,
    };
    let (ring, _consumer) = rtrb::RingBuffer::new(65_536);
    let mut producer = Some(ring);
    let mut block = vec![0.0; 512 * CHANNELS];

    let reopened = apply_output_change(
        &mut sink,
        OutputChange::Reopened(format, rtrb::RingBuffer::new(65_536).0),
        &mut producer,
        &mut block,
        &mut events,
    );
    assert!(reopened.state_due);
    assert!(!reopened.close_output);
    assert!(sink.state().playing);

    let lost = apply_output_change(
        &mut sink,
        OutputChange::Lost("no default device".to_owned()),
        &mut producer,
        &mut block,
        &mut events,
    );
    assert!(lost.state_due);
    // A lost stream must be dropped, or `poll` is never called and a later Play renders into a
    // dead ring. Dropping it lets the 250 ms poll reopen the stream.
    assert!(lost.close_output);
    assert!(!sink.state().playing);
    assert!(producer.is_none());
}
