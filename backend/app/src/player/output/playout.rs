use std::{
    fmt,
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

use log::*;
use noar_engine::{
    AsyncPlayout, AudioLevelCallback, ClipBreaks, ClipResult, HlsHealth, LogLevel, LogoConfig,
    LogoFade, OutputConfig, Preloader, RecordingConfig, RecordingEncodeConfig,
};
use tokio::{task::JoinHandle, time::sleep};
use tokio_util::sync::CancellationToken;

use crate::{
    file::norm_abs_path,
    player::{
        as_run::{self, AiredEnd},
        controller::{ChannelManager, RunningConfigGuard, loudness_config},
        input::source_generator,
        schedule::{self, InterruptedClip},
        utils::{Media, get_delta, sec_to_time},
    },
    utils::{
        config::{ENGINE_AUDIO_SAMPLE_RATE, OutputMode, PlayoutConfig, RecordingSource},
        control::{PlayerCtl, control_state},
        errors::ServiceError,
        logo_marks::clip_marks,
    },
};

const HLS_RATE_CORRECTION_DEADBAND_SECONDS: f64 = 0.1;
const HLS_RATE_CORRECTION_MAX_SECONDS: f64 = 2.0;
const HLS_RATE_CORRECTION_MIN_RATE: f64 = 0.98;
const HLS_RATE_CORRECTION_MAX_RATE: f64 = 1.02;
const HLS_RATE_CORRECTION_MAX_DELTA_FACTOR: f64 = 1.0;
/// The next clip opens this long before the one on air ends.
const PRELOAD_LEAD_SECONDS: f64 = 10.0;

/// The channel's L-shape graphic, sized to the output. One that cannot be
/// read leaves the L-shape off rather than the channel.
/// The channel's logo as configured, or none when it is off.
pub fn channel_logo(config: &PlayoutConfig) -> Option<LogoConfig> {
    config.processing.add_logo.then(|| LogoConfig {
        path: config.processing.logo_path.clone(),
        scale: (!config.processing.logo_scale.trim().is_empty())
            .then(|| config.processing.logo_scale.clone()),
        opacity: config.processing.logo_opacity,
        position: config.processing.logo_position.clone(),
    })
}

/// Puts the channel's saved logo (image, size, opacity and place) on air
/// without restarting, sized for the output the playout runs with. An image
/// that cannot be read leaves the logo on air as it was.
pub fn load_logo(manager: &ChannelManager, config: &PlayoutConfig, width: u32, height: u32) {
    if let Err(error) = load_logo_inner(manager, config, width, height, false, || Some(())) {
        warn!(channel = config.general.channel_id; "Logo model not changed on air: {error}");
    }
}

pub(crate) fn refresh_logo_guarded<G>(
    manager: &ChannelManager,
    config: &PlayoutConfig,
    width: u32,
    height: u32,
    before_commit: impl FnMut() -> Option<G>,
) -> Result<(), ServiceError> {
    load_logo_inner(manager, config, width, height, true, before_commit)
}

fn load_logo_inner<G>(
    manager: &ChannelManager,
    config: &PlayoutConfig,
    width: u32,
    height: u32,
    refresh: bool,
    mut before_commit: impl FnMut() -> Option<G>,
) -> Result<(), ServiceError> {
    use crate::graphics::{Animation, graphic_spec_for_channel_controlled};

    let model = config.logo_model.as_ref();
    let prepared = model
        .map(|model| {
            graphic_spec_for_channel_controlled(model, &std::collections::HashMap::new(), config)
        })
        .transpose()?;
    let primary = prepared
        .as_ref()
        .map_or(usize::MAX, |(_, primary)| *primary);
    let spec = prepared.map(|(spec, _)| spec);
    let image = model.and_then(|model| {
        model
            .layers
            .iter()
            .find(|layer| Some(layer.id.as_str()) == model.control_layer_id.as_deref())
    });
    let transition = |animation| {
        if animation == Animation::None {
            noar_engine::LogoTransition::Cut
        } else {
            noar_engine::LogoTransition::Fade
        }
    };

    if let Some(image) = image {
        let Some(_publication) = before_commit() else {
            return Ok(());
        };
        manager
            .logo_control
            .set_transitions(noar_engine::LogoTransitions {
                show: transition(image.animation_in),
                hide: transition(image.animation_out),
                seconds: Some(f64::from(image.animation_ms.max(1)) / 1000.0),
            });
    }

    let spec = spec.as_ref().filter(|spec| !spec.layers.is_empty());
    let clip_animation = image.map(|image| image.clip_animation_ms.unwrap_or(image.animation_ms));
    let enabled = model.is_some_and(|model| model.always_on == Some(true));

    if refresh {
        manager.logo_control.refresh_model_guarded(
            spec,
            primary,
            clip_animation,
            enabled,
            (width, height),
            before_commit,
        )
    } else {
        manager
            .logo_control
            .set_model(spec, primary, clip_animation, enabled, width, height)
    }
    .map_err(|error| ServiceError::Conflict(error.to_string()))?;

    Ok(())
}

pub async fn load_lshape(manager: &ChannelManager, config: &PlayoutConfig) {
    async fn load(manager: &ChannelManager, config: &PlayoutConfig) -> Result<(), ServiceError> {
        use crate::{
            db::{handles, models::GraphicsRole},
            graphics::{LayerKind, graphic_spec_for_channel_controlled},
        };

        let bindings = handles::select_graphics_bindings(&manager.db_pool, manager.id).await?;
        let Some(binding) = bindings
            .iter()
            .find(|binding| binding.role == GraphicsRole::Lshape)
        else {
            manager
                .lshape_control
                .set_graphic(None, 0, 0)
                .map_err(|error| ServiceError::Conflict(error.to_string()))?;
            return Ok(());
        };
        let template =
            handles::select_graphics_template(&manager.db_pool, manager.id, binding.template_id)
                .await?
                .ok_or_else(|| {
                    ServiceError::Conflict("Missing channel L-shape model".to_string())
                })?;
        let has_art = template.layers.iter().any(|layer| {
            layer.visible
                && match layer.kind {
                    LayerKind::Video => false,
                    LayerKind::Image => layer
                        .image
                        .as_deref()
                        .is_some_and(|image| !image.is_empty()),
                    LayerKind::Text => !layer.text.is_empty(),
                    LayerKind::Clock => true,
                    LayerKind::Box => layer.fill.is_some() || layer.style.stroke.is_some(),
                }
        });

        if !has_art {
            manager
                .lshape_control
                .set_graphic(None, 0, 0)
                .map_err(|error| ServiceError::Conflict(error.to_string()))?;
            return Ok(());
        }

        let (spec, primary) = graphic_spec_for_channel_controlled(
            &template,
            &std::collections::HashMap::new(),
            config,
        )?;
        let control = manager.lshape_control.clone();
        let running = manager.running_config();
        let (width, height) = running
            .as_deref()
            .map_or((config.output.width, config.output.height), |running| {
                (running.output.width, running.output.height)
            });
        tokio::task::spawn_blocking(move || {
            control.set_template_controlled(&spec, primary, width, height)
        })
        .await
        .map_err(|_| ServiceError::InternalServerError)?
        .map_err(|error| ServiceError::Conflict(error.to_string()))?;
        Ok(())
    }

    if let Err(error) = load(manager, config).await {
        let _ = manager.lshape_control.set_graphic(None, 0, 0);
        warn!(channel = config.general.channel_id; "L-shape off: {error}");
    }
}

/// Before a clip plays: clear any logo or L-shape of the clip before it.
/// Graphics inside a video are now cues that put templates on and off air.
/// Between two clips longer than this, the log says where the time went:
/// the HLS watchdog restarts the playout once the muxer waits three segments.
const SLOW_SWITCH: Duration = Duration::from_secs(1);

/// The steps NoAr takes between two clips, and how long each took.
struct SwitchTimer {
    started: Instant,
    last: Instant,
    steps: Vec<(&'static str, Duration)>,
}

impl SwitchTimer {
    fn start() -> Self {
        let now = Instant::now();
        Self {
            started: now,
            last: now,
            steps: Vec::new(),
        }
    }

    fn mark(&mut self, step: &'static str) {
        let now = Instant::now();
        self.steps.push((step, now - self.last));
        self.last = now;
    }

    fn summary(&self) -> String {
        self.steps
            .iter()
            .map(|(step, took)| format!("{step} {:.3} s", took.as_secs_f64()))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn report(&self, channel: i32, source: &str) {
        let total = self.started.elapsed();
        if total >= SLOW_SWITCH {
            warn!(channel = channel;
                "Slow switch to <span class=\"log-addr\">{source}</span>: <span class=\"log-number\">{:.3}s</span> between clips ({})",
                total.as_secs_f64(),
                self.summary()
            );
        } else {
            debug!(channel = channel;
                "Switch to {source} took {:.3} s ({})",
                total.as_secs_f64(),
                self.summary()
            );
        }
    }
}

async fn reset_clip_graphics(playout: &AsyncPlayout, config: &PlayoutConfig) {
    let (width, height) = (config.output.width, config.output.height);
    let _ = playout
        .logo_control()
        .set_clip_position(None, width, height);
    let logo = playout.logo_control();
    let control = playout.lshape_control();
    let _ = tokio::task::spawn_blocking(move || {
        let _ = logo.set_clip_image(None, width, height);
        let _ = control.set_clip_model_art(None, width, height);
    })
    .await;
}

async fn load_startup_graphics(
    manager: &ChannelManager,
) -> Result<(PlayoutConfig, RunningConfigGuard), ServiceError> {
    let graphics_loading = manager.graphics_takes.lock_publication().await;
    let config = manager.config.read().await.clone();
    let running_config = manager.track_running_config(config.clone());
    validate_supported_config(&config)?;

    manager
        .audio_effects
        .set_volume(config.audio.volume)
        .map_err(engine_error)?;
    if let Ok(mut audio_level) = manager.audio_level.lock() {
        *audio_level = None;
    }
    if let Ok(mut last_output) = manager.last_output.lock() {
        *last_output = None;
    }
    manager.logo_control.set_transitions(
        config
            .processing
            .logo_transitions()
            .map_err(ServiceError::Conflict)?,
    );
    load_logo(manager, &config, config.output.width, config.output.height);
    load_lshape(manager, &config).await;
    crate::graphics::load_channel_ticker(manager).await?;
    drop(graphics_loading);

    Ok((config, running_config))
}

pub async fn player(manager: ChannelManager) -> Result<(), ServiceError> {
    let _graphics_lifecycle = manager.graphics_takes.lifecycle_guard();
    let (config, _running_config) = load_startup_graphics(&manager).await?;
    let output_config = engine_output_config(
        &config,
        manager.audio_effects.clone(),
        manager.live_loudness.clone(),
        manager.loudness_meter.clone(),
        manager.audio_level.clone(),
        manager.last_output.clone(),
        desktop_control_callback(manager.clone()),
    )?
    .with_preview_url(Some(manager.preview.url().to_string()))
    .with_logo_control(manager.logo_control.clone())
    .with_lshape_control(manager.lshape_control.clone())
    .with_graphics_control(manager.graphics_control.clone())
    .with_splice_control(manager.splice_control.clone())
    .with_output_link(manager.output_link.clone())
    .with_extra_outputs(extra_outputs(&manager, &config));
    let playout = open_playout(&config, output_config.clone()).await?;
    *manager.playback_control.lock().await = playout.playback_control();
    *manager.preloader.lock().await = playout.preloader();
    if config.output.mode == OutputMode::Desktop {
        #[cfg(feature = "desktop-cpu")]
        info!(channel = config.general.channel_id;
            "Desktop output uses backend/engine winit/softbuffer CPU renderer"
        );
        #[cfg(not(feature = "desktop-cpu"))]
        info!(channel = config.general.channel_id;
            "Desktop output uses backend/engine winit/wgpu renderer"
        );
    }

    // Background work that ends with the play loop, also when the stop gives
    // up waiting and drops this run.
    let ticker_cancel = CancellationToken::new();
    let _ticker_guard = ticker_cancel.clone().drop_guard();

    as_run::close_unfinished(&manager).await;

    // Scheduled events: the ticker queues them, the play loop airs them. An
    // event cut by the stop goes back on air first.
    manager.schedule.reset();
    schedule::resume_unfinished(&manager).await;
    let ticker = tokio::spawn(schedule::run_ticker(manager.clone(), ticker_cancel.clone()));
    // Graphics at a set time: the logo and the L-shape, never the programme.
    let graphics_ticker = tokio::spawn(crate::player::graphics_schedule::run_graphics_ticker(
        manager.clone(),
        ticker_cancel.clone(),
    ));

    let dynamic_graphics = tokio::spawn(crate::graphics::run_dynamic_graphics(
        manager.clone(),
        ticker_cancel.clone(),
    ));

    let data_sources = tokio::spawn(crate::graphics::sources::run(
        manager.clone(),
        ticker_cancel.clone(),
    ));

    let result = match config.output.mode {
        OutputMode::HLS => play_hls(manager.clone(), &config, &playout).await,
        _ => play_loop(manager.clone(), &config, &playout, None).await,
    };

    ticker_cancel.cancel();
    let _ = ticker.await;
    let _ = graphics_ticker.await;
    let _ = dynamic_graphics.await;
    let _ = data_sources.await;

    let finish_result = playout.finish().await.map_err(engine_error);
    result?;
    finish_result
}

/// The channel's extra outputs that are on, for the engine, each keeping
/// the status it had before a restart. One that cannot be described is left
/// out and said so: it never keeps the channel off air.
fn extra_outputs(
    manager: &ChannelManager,
    config: &PlayoutConfig,
) -> Vec<noar_engine::ExtraOutput> {
    let mut links = manager
        .extra_links
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let previous = std::mem::take(&mut *links);
    let mut outputs = Vec::new();

    for extra in config
        .extra_outputs
        .iter()
        .flatten()
        .filter(|extra| extra.enabled)
    {
        let link = previous
            .iter()
            .find(|known| extra.id > 0 && known.id == extra.id)
            .map(|known| known.link.clone())
            .unwrap_or_default();
        // Subtitles go with HLS only; settings that cannot make them leave
        // out that output alone.
        let subtitle = if extra.mode == OutputMode::HLS {
            config.processing.hls_subtitle()
        } else {
            Ok(None)
        };
        match subtitle.and_then(|subtitle| {
            extra.engine(
                &config.output,
                &config.channel.public,
                subtitle,
                link.clone(),
            )
        }) {
            Ok(output) => outputs.push(output),
            Err(error) => {
                error!(channel = config.general.channel_id;
                    "Extra output \"{}\" is left out: {error}", extra.label.trim()
                );
                continue;
            }
        }
        links.push(crate::player::controller::ExtraLink {
            id: extra.id,
            label: extra.label.trim().to_string(),
            mode: extra.mode.to_string(),
            link,
        });
    }

    outputs
}

async fn play_hls(
    manager: ChannelManager,
    config: &PlayoutConfig,
    playout: &AsyncPlayout,
) -> Result<(), ServiceError> {
    let hls_duration = u64::from(config.output.hls_segment_duration);
    let hls_health = playout
        .hls_health()
        .ok_or_else(|| ServiceError::Conflict("HLS output has no health monitor".to_string()))?;
    let watchdog_token = CancellationToken::new();
    // A dropped run must not leave its watchdog restarting the next one.
    let _watchdog_guard = watchdog_token.clone().drop_guard();
    let mut watchdog = tokio::spawn(hls_watchdog(
        config.general.channel_id,
        hls_health,
        Duration::from_secs(hls_duration),
        playout.playback_control(),
        watchdog_token.clone(),
    ));

    let result = tokio::select! {
        result = &mut watchdog => {
            result??;
            Ok(())
        }
        result = play_loop(manager, config, playout, Some(watchdog_token.clone())) => result,
    };

    watchdog_token.cancel();
    result
}

async fn hls_watchdog(
    channel_id: i32,
    hls_health: HlsHealth,
    hls_time: Duration,
    playback_control: noar_engine::PlaybackControl,
    cancel_token: CancellationToken,
) -> Result<(), ServiceError> {
    let mut init = true;
    let timeout = hls_time * 3;

    loop {
        if cancel_token.is_cancelled() {
            break;
        }
        let sleep_time = if init {
            init = false;
            timeout
        } else {
            hls_time
        };

        tokio::select! {
            _ = cancel_token.cancelled() => break,
            _ = sleep(sleep_time) => {}
        }

        if cancel_token.is_cancelled() {
            break;
        }

        let age = hls_health.last_muxed_age();
        if age > timeout {
            error!(channel = channel_id;
                "HLS muxer made no progress for <span class=\"log-number\">{:.3}s</span>; restarting playout",
                age.as_secs_f32()
            );
            playback_control.restart_playout();
            return Err(ServiceError::Conflict("HLS muxer stalled".to_string()));
        }
    }

    Ok(())
}

async fn play_loop(
    manager: ChannelManager,
    config: &PlayoutConfig,
    playout: &AsyncPlayout,
    cancel_token: Option<CancellationToken>,
) -> Result<(), ServiceError> {
    let id = config.general.channel_id;
    let mut node_sources = source_generator(manager.clone()).await;
    let mut interrupted: Option<InterruptedClip> = None;
    // The clip opened ahead for the next turn.
    let mut preloaded: Option<String> = None;
    // The run of commercials on air or next has had its SCTE-35 break.
    let mut break_announced = false;
    // Time spent between two clips, kept across a scheduled event so the
    // way back to the playlist is measured too.
    let mut switch: Option<SwitchTimer> = None;

    loop {
        let timer = switch.get_or_insert_with(SwitchTimer::start);
        // A due scheduled event airs between clips; afterwards the playlist
        // restarts from the time shift the event left behind.
        match schedule::play_queued_event(&manager, config, playout, interrupted.take()).await? {
            Some(true) => {
                manager.channel.lock().await.active = false;
                request_shutdown(&manager.shutdown);
                return Ok(());
            }
            Some(false) => {
                // The event itself aired: measure from its end.
                *timer = SwitchTimer::start();
                node_sources = source_generator(manager.clone()).await;
                timer.mark("playlist rebuilt after the event");
                continue;
            }
            None => timer.mark("scheduled events checked"),
        }

        let Some(node) = node_sources.next().await else {
            break;
        };
        timer.mark("next playlist entry");

        *manager.current_media.lock().await = Some(node.clone());
        // A clip started: the output is open, so the playout is on air.
        manager.clear_failure();

        if cancel_token
            .as_ref()
            .is_some_and(CancellationToken::is_cancelled)
            || !manager.is_alive.load(Ordering::SeqCst)
        {
            break;
        }

        if node.skip {
            continue;
        }

        // An empty source is intentional when playlist and configured filler
        // are both unavailable: noar-engine then generates black video/silence.
        // Keep that implementation detail out of the player input, but make
        // it explicit in the operator-facing log.
        let display_source = if node.source.is_empty() {
            "dummy-generation"
        } else {
            &node.source
        };

        if node.audio.is_empty() {
            info!(channel = id;
                "Play for <span class=\"log-number\">{}</span>: <span class=\"log-addr\">{}</span>",
                sec_to_time(node.out - node.seek),
                display_source
            );
        } else {
            info!(channel = id;
                "Play for <span class=\"log-number\">{}</span>: <span class=\"log-addr\">{}</span> + audio: <span class=\"log-addr\">{}</span>",
                sec_to_time(node.out - node.seek),
                display_source,
                node.audio
            );
        }

        if config.task.enable {
            if config.task.path.is_file() {
                manager.spawn_task_runner().await;
            } else {
                error!(channel = id;
                    "<span class=\"log-cmd\">{:?}</span> executable not exists!",
                    config.task.path
                );
            }
        }

        // Something else came first: the clip opened ahead is not needed.
        if let Some(path) = preloaded.take_if(|path| *path != node.source) {
            playout.preloader().forget(&path);
        }

        let duration = playout_duration(&node);
        if let Some(timer) = switch.as_mut() {
            timer.mark("clip announced");
        }
        let next_preload = match (duration, next_source(&manager).await) {
            (Some(duration), Some(next)) => {
                preloaded = Some(next.clone());

                Some(preload_later(playout.preloader(), next, duration))
            }
            _ => None,
        };
        let playout_rate = if config.output.mode == OutputMode::HLS {
            hls_playout_rate(config, &manager, &node, duration).await
        } else {
            1.0
        };
        // Commercials and idents air without the logo.
        let logo_off = node.logo_off();
        // An entry marked while building the playlist keeps its own marks;
        // other entries use the video's, from the storage.
        let mut timer = switch.take().unwrap_or_else(SwitchTimer::start);
        timer.mark("next clip and playout rate");
        let marks = match &node.marks {
            Some(marks) => marks.clone(),
            None => clip_marks(&config.channel.storage, &node.source).await,
        };
        timer.mark("video marks read");
        reset_clip_graphics(playout, config).await;
        timer.mark("clip graphics reset");
        let mut breaks = playlist_breaks(&manager, config, &node, &mut break_announced).await;
        // Breaks marked inside the video itself, when it is not a commercial.
        if !node.ad {
            breaks.within = marks.breaks_in_clip(node.seek, duration);
        }
        manager.splice_control.plan_next_clip(breaks.clone());
        timer.mark("ad breaks planned");
        let aired = as_run::record_start(&manager, as_run::programme_entry(config, &node)).await;
        timer.mark("as-run recorded");
        let clip_started = std::time::Instant::now();
        let _cues =
            crate::player::clip_cues::run_clip_cues(&manager, marks.cues_in_clip(node.seek));
        timer.report(id, display_source);
        let result = playout
            .play_with_timing_logo_fade_rate_and_audio(
                node.source.clone(),
                (node.seek > 0.0).then_some(node.seek),
                duration,
                (!node.audio.is_empty()).then(|| node.audio.clone()),
                subtitle_media_path(config, &node.source),
                LogoFade {
                    fade_in: !logo_off && node.last_ad,
                    fade_out: !logo_off && node.next_ad,
                    // Commercials keep the logo off even without a programme
                    // fading it out before them (a playlist that opens on one).
                    hidden: logo_off,
                    ..LogoFade::default()
                },
                playout_rate,
            )
            .await;

        if let Some(task) = next_preload {
            task.abort();
        }

        // A clip cut short called off the break after it; the commercials,
        // when they come, open one of their own.
        if breaks.after.is_some() && !matches!(result, Ok(ClipResult::Played)) {
            break_announced = false;
        }

        let end = match &result {
            Ok(result) => as_run::programme_end(&manager, result),
            Err(error) => AiredEnd::Failed(error.to_string()),
        };

        as_run::record_end(&manager, aired, end).await;

        match result.map_err(engine_error)? {
            ClipResult::LiveEnded => {
                info!(channel = id;
                    "Live input ended; reinitialize playlist at current time"
                );
                manager.list_init.store(true, Ordering::SeqCst);
                node_sources = source_generator(manager.clone()).await;
                continue;
            }
            ClipResult::Played => {}
            ClipResult::Skipped => {
                if manager.schedule.has_queued() {
                    interrupted = Some(InterruptedClip {
                        source: node.source.clone(),
                        title: node.title.clone(),
                        position: node.seek + clip_started.elapsed().as_secs_f64(),
                        program: None,
                    });
                }

                // Global shutdown also uses `skip_current` to interrupt the
                // decoder. That expected cleanup must not look like a manual
                // skip in the log.
                if manager.is_alive.load(Ordering::SeqCst) {
                    debug!(channel = id; "Skipped current clip by control command");
                }
            }
            ClipResult::Fallback { reason } => {
                if !node.source.is_empty() {
                    error!(channel = id;
                        "failed while playing {}: {reason}; fallback generated",
                        display_source
                    );
                }
            }
            ClipResult::Stopped => {
                // Only the desktop output ever produces `Stopped` (the user
                // closed the player window or pressed Escape). Returning
                // `Ok(())` here alone would make the channel supervisor
                // treat this as "finished without error" and immediately
                // restart the channel/window. Explicitly deactivate the
                // channel and request the process-wide shutdown. Returning
                // lets `player()` finish the engine before `main` stops all
                // remaining channels.
                info!(channel = id;
                    "Desktop player window closed; shutting down NoAr"
                );
                manager.channel.lock().await.active = false;
                request_shutdown(&manager.shutdown);
                return Ok(());
            }
        }

        if let Some(token) = &cancel_token {
            tokio::select! {
                _ = token.cancelled() => break,
                _ = sleep(Duration::from_millis(1)) => {}
            }
        }
    }

    Ok(())
}

/// The SCTE-35 break around `node`: one that follows it, announced ahead,
/// when commercials come next; one that starts with it when it opens a run
/// of commercials no earlier clip announced.
async fn playlist_breaks(
    manager: &ChannelManager,
    config: &PlayoutConfig,
    node: &Media,
    announced: &mut bool,
) -> ClipBreaks {
    if !config.scte35.enable {
        return ClipBreaks::default();
    }

    if node.ad && *announced {
        return ClipBreaks::default();
    }

    let commercials_next: f64 = {
        let index = manager.current_index.load(Ordering::SeqCst);
        let list = manager.current_list.lock().await;

        list.iter()
            .skip(index)
            .take_while(|media| media.ad)
            .filter_map(playout_duration)
            .sum()
    };
    let (run, breaks) = if node.ad {
        let run = playout_duration(node).unwrap_or_default() + commercials_next;

        (
            run,
            ClipBreaks {
                at_start: Some(run),
                after: None,
                within: Vec::new(),
            },
        )
    } else {
        *announced = false;

        if commercials_next <= 0.0 {
            return ClipBreaks::default();
        }

        (
            commercials_next,
            ClipBreaks {
                at_start: None,
                after: Some(commercials_next),
                within: Vec::new(),
            },
        )
    };

    *announced = true;

    if config.scte35.signals(run) {
        breaks
    } else {
        warn!(channel = config.general.channel_id;
            "SCTE-35: commercials of <span class=\"log-number\">{run:.1}</span> s not signalled; breaks run from {} to {} s",
            config.scte35.min_break,
            config.scte35.max_break
        );
        ClipBreaks::default()
    }
}

/// The clip after the one on air, in playlist order.
async fn next_source(manager: &ChannelManager) -> Option<String> {
    let index = manager.current_index.load(Ordering::SeqCst);
    let list = manager.current_list.lock().await;

    list.get(index)
        .map(|media| media.source.clone())
        .filter(|source| !source.trim().is_empty())
}

/// Open `next` shortly before the clip on air ends, so the switch to it is
/// immediate. Earlier would keep a network source waiting for long.
pub(crate) fn preload_later(preloader: Preloader, next: String, on_air: f64) -> JoinHandle<()> {
    let wait = Duration::from_secs_f64((on_air - PRELOAD_LEAD_SECONDS).max(0.0));

    tokio::spawn(async move {
        sleep(wait).await;
        preloader.preload(&next);
    })
}

async fn hls_playout_rate(
    config: &PlayoutConfig,
    manager: &ChannelManager,
    node: &Media,
    duration: Option<f64>,
) -> f64 {
    if node.seek > 0.0 || manager.list_init.load(Ordering::SeqCst) {
        return 1.0;
    }

    let Some(begin) = node.begin else {
        return 1.0;
    };
    let clip_duration = duration.unwrap_or(node.out - node.seek);
    let (delta, _) = get_delta(config, &begin);
    let time_shift = manager.channel.lock().await.time_shift;
    let shifted_delta = delta - time_shift;
    let rate = hls_rate_correction(shifted_delta, clip_duration);

    if rate != 1.0 {
        debug!(channel = config.general.channel_id;
            "Apply HLS playout rate correction: <span class=\"log-number\">{rate:.5}</span> for delta <span class=\"log-number\">{shifted_delta:.3}</span>s"
        );
    }

    rate
}

fn hls_rate_correction(delta: f64, clip_duration: f64) -> f64 {
    if !delta.is_finite()
        || !clip_duration.is_finite()
        || clip_duration <= 0.0
        || delta.abs() < HLS_RATE_CORRECTION_DEADBAND_SECONDS
        || delta.abs() > clip_duration * HLS_RATE_CORRECTION_MAX_DELTA_FACTOR
    {
        return 1.0;
    }

    let correction = delta.clamp(
        -HLS_RATE_CORRECTION_MAX_SECONDS,
        HLS_RATE_CORRECTION_MAX_SECONDS,
    );
    let corrected_duration = clip_duration + correction;
    if corrected_duration <= 0.0 {
        return 1.0;
    }

    (clip_duration / corrected_duration)
        .clamp(HLS_RATE_CORRECTION_MIN_RATE, HLS_RATE_CORRECTION_MAX_RATE)
}

async fn open_playout(
    config: &PlayoutConfig,
    output_config: OutputConfig,
) -> Result<AsyncPlayout, ServiceError> {
    let fallback_duration = config.storage.filler_path.metadata().map_or(10.0, |_| 10.0);

    match config.output.mode {
        OutputMode::HLS => {
            let hls_streams = config
                .output
                .hls_streams()
                .map_err(ServiceError::Conflict)?;
            let hls_subtitle = config
                .processing
                .hls_subtitle()
                .map_err(ServiceError::Conflict)?;
            let hls_muxer_streams = if hls_subtitle.is_some() || hls_streams.len() > 1 {
                hls_streams
            } else {
                Vec::new()
            };

            AsyncPlayout::open_hls(
                hls_playlist_path(config)?.to_string_lossy().to_string(),
                output_config,
                fallback_duration,
                hls_muxer_streams,
                hls_subtitle,
                config.output.hls_segment_duration,
                config.output.hls_list_size,
            )
            .await
            .map_err(engine_error)
        }
        OutputMode::Stream => {
            AsyncPlayout::open_stream(output_url(config)?, output_config, fallback_duration)
                .await
                .map_err(engine_error)
        }
        OutputMode::Sdi => AsyncPlayout::open_decklink(
            config.output.stream_url.trim(),
            output_config,
            fallback_duration,
        )
        .await
        .map_err(engine_error),
        OutputMode::Ndi => AsyncPlayout::open_ndi(
            config.output.stream_url.trim(),
            output_config,
            fallback_duration,
        )
        .await
        .map_err(engine_error),
        OutputMode::Desktop => open_desktop_playout(output_config, fallback_duration).await,
    }
}

#[cfg(any(feature = "desktop", feature = "desktop-cpu"))]
async fn open_desktop_playout(
    output_config: OutputConfig,
    fallback_duration: f64,
) -> Result<AsyncPlayout, ServiceError> {
    AsyncPlayout::open_desktop(output_config, fallback_duration)
        .await
        .map_err(engine_error)
}

#[cfg(not(any(feature = "desktop", feature = "desktop-cpu")))]
async fn open_desktop_playout(
    _output_config: OutputConfig,
    _fallback_duration: f64,
) -> Result<AsyncPlayout, ServiceError> {
    Err(ServiceError::Conflict(
        "desktop output is not available because noar was built without the desktop feature"
            .to_string(),
    ))
}

fn engine_output_config(
    config: &PlayoutConfig,
    audio_effects: noar_engine::AudioEffectsControl,
    live_loudness: noar_engine::LiveLoudnessControl,
    loudness_meter: noar_engine::LoudnessMeterControl,
    audio_level: std::sync::Arc<std::sync::Mutex<Option<noar_engine::AudioLevel>>>,
    last_output: std::sync::Arc<std::sync::Mutex<Option<std::time::Instant>>>,
    desktop_control_callback: noar_engine::DesktopControlCallback,
) -> Result<OutputConfig, ServiceError> {
    let width = config.output.width;
    let height = config.output.height;
    if width == 0 || height == 0 {
        return Err(ServiceError::Conflict(
            "output size must be greater than zero".to_string(),
        ));
    }
    if !config.output.fps.is_finite() || config.output.fps <= 0.0 {
        return Err(ServiceError::Conflict(
            "output fps must be a positive number".to_string(),
        ));
    }
    let fps = config.output.fps.round() as u32;

    let media_log_level = config
        .logging
        .media_level
        .parse::<LogLevel>()
        .map_err(ServiceError::Conflict)?;
    let ingest_log_level = config
        .logging
        .ingest_level
        .parse::<LogLevel>()
        .map_err(ServiceError::Conflict)?;

    let recording = recording_config(config)?;
    // Source selection is activated at startup, after any pending restart.
    live_loudness.update(
        config.audio.loudness_scope != "off",
        loudness_config(&config.audio),
    );

    Ok(
        OutputConfig::new(width, height, fps, ENGINE_AUDIO_SAMPLE_RATE)
            .with_audio_effects(audio_effects)
            .with_loudness_scope(match config.audio.loudness_scope.as_str() {
                "all" => noar_engine::LoudnessScope::All,
                "live" => noar_engine::LoudnessScope::Live,
                _ => noar_engine::LoudnessScope::Off,
            })
            .with_live_loudness_control(live_loudness)
            .with_loudness_meter_control(loudness_meter)
            .with_audio_level_callback(Some(AudioLevelCallback::new(move |level| {
                if let Ok(mut audio_level) = audio_level.lock() {
                    *audio_level = Some(level);
                }
                if let Ok(mut last_output) = last_output.lock() {
                    *last_output = Some(std::time::Instant::now());
                }
            })))
            .with_desktop_fullscreen(config.output.desktop_fullscreen)
            .with_desktop_control_callback(desktop_control_callback)
            .with_logging(media_log_level, ingest_log_level)
            .with_log_ignore_lines(config.logging.ignore_lines.clone())
            .with_channel_id(config.general.channel_id)
            .with_stream_type(config.output.stream_type.engine_stream_type())
            .with_stream_format(config.output.stream_format.clone())
            .with_encoding(
                config.output.video_codec.clone(),
                config.output.video_options.clone(),
                config.output.audio_codec.clone(),
                config.output.audio_options.clone(),
                u64::from(config.output.audio_bitrate) * 1_000,
            )
            .with_output_sample_rate(Some(config.output.audio_sample_rate))
            .with_protocol_options(config.output.protocol_options.clone())
            .with_muxer_options(config.output.muxer_options.clone())
            .with_metadata_options(config.output.metadata_options.clone())
            .with_recording(recording)
            .with_scte35(config.scte35.engine_config()),
    )
}

fn recording_config(config: &PlayoutConfig) -> Result<Option<RecordingConfig>, ServiceError> {
    let recording = &config.recording;
    if !recording.enable {
        return Ok(None);
    }

    match recording.source {
        RecordingSource::Stream => {
            if config.output.mode != OutputMode::Stream {
                return disable_incompatible_recording(
                    config,
                    "source \"stream\" requires stream output",
                );
            }
            if recording.source_output_id != Some(config.output.id) {
                return disable_incompatible_recording(
                    config,
                    "the configured stream source is not the active output",
                );
            }
            Ok(Some(
                RecordingConfig::new(recording.path.clone(), recording.segment_duration)
                    .with_channel_id(Some(config.general.channel_id))
                    .with_retention_days(recording.retention_days)
                    .with_minimum_free_space_gb(recording.minimum_free_space_gb),
            ))
        }
        RecordingSource::HlsVariant => {
            if config.output.mode != OutputMode::HLS {
                return disable_incompatible_recording(
                    config,
                    "source \"hls_variant\" requires HLS output",
                );
            }
            if recording.source_output_id != Some(config.output.id) {
                return disable_incompatible_recording(
                    config,
                    "the configured HLS source is not the active output",
                );
            }
            let stream_index = config
                .output
                .hls_streams()
                .map_err(ServiceError::Conflict)?
                .iter()
                .position(|variant| variant.name == recording.variant)
                .ok_or_else(|| {
                    ServiceError::Conflict("recording HLS variant is unavailable".to_string())
                })?;
            Ok(Some(
                RecordingConfig::new(recording.path.clone(), recording.segment_duration)
                    .with_channel_id(Some(config.general.channel_id))
                    .with_video_stream_index(stream_index)
                    .with_retention_days(recording.retention_days)
                    .with_minimum_free_space_gb(recording.minimum_free_space_gb),
            ))
        }
        RecordingSource::Encode => Ok(Some(
            RecordingConfig::new(recording.path.clone(), recording.segment_duration)
                .with_channel_id(Some(config.general.channel_id))
                .with_retention_days(recording.retention_days)
                .with_minimum_free_space_gb(recording.minimum_free_space_gb)
                .with_encode(RecordingEncodeConfig {
                    width: if recording.width == 0 {
                        config.output.width
                    } else {
                        recording.width
                    },
                    height: if recording.height == 0 {
                        config.output.height
                    } else {
                        recording.height
                    },
                    video_codec: recording.video_codec.clone(),
                    video_options: recording.video_options.clone(),
                    audio_codec: recording.audio_codec.clone(),
                    audio_options: recording.audio_options.clone(),
                    audio_bitrate: u64::from(recording.audio_bitrate) * 1_000,
                }),
        )),
    }
}

fn disable_incompatible_recording(
    config: &PlayoutConfig,
    reason: &str,
) -> Result<Option<RecordingConfig>, ServiceError> {
    warn!(channel = config.general.channel_id;
        "Recording disabled for this run: {reason}; active output is {}",
        config.output.mode
    );
    Ok(None)
}

fn desktop_control_callback(manager: ChannelManager) -> noar_engine::DesktopControlCallback {
    let runtime = tokio::runtime::Handle::current();
    let pool = manager.db_pool.clone();

    noar_engine::DesktopControlCallback::new(move |command| {
        let manager = manager.clone();
        let pool = pool.clone();
        let control = match command {
            noar_engine::DesktopControlCommand::Back => PlayerCtl::Back,
            noar_engine::DesktopControlCommand::Next => PlayerCtl::Next,
            noar_engine::DesktopControlCommand::Reset => PlayerCtl::Reset,
        };

        if manager.is_processing.swap(true, Ordering::SeqCst) {
            return;
        }

        runtime.spawn(async move {
            if let Err(error) = control_state(&pool, &manager, &control).await {
                error!(channel = manager.id; "desktop control failed: {error}");
            }
            manager.is_processing.store(false, Ordering::SeqCst);
        });
    })
}

fn validate_supported_config(config: &PlayoutConfig) -> Result<(), ServiceError> {
    config.output.validate().map_err(ServiceError::Conflict)?;

    let audio = &config.audio;
    if !audio.volume.is_finite() || !(0.0..=1.5).contains(&audio.volume) {
        return Err(ServiceError::Conflict(
            "audio volume must be between 0.0 and 1.5".to_string(),
        ));
    }
    Ok(())
}

fn subtitle_media_path(config: &PlayoutConfig, source: &str) -> Option<String> {
    if !config.processing.vtt_enable {
        return None;
    }

    let sidecar = Path::new(source).with_extension("vtt");
    if sidecar.is_file() {
        return Some(source.to_string());
    }

    config.processing.vtt_dummy.as_ref().and_then(|dummy| {
        let (dummy_path, _, _) = norm_abs_path(&config.storage.path, dummy).ok()?;
        dummy_path
            .is_file()
            .then(|| dummy_path.to_string_lossy().to_string())
    })
}

fn output_url(config: &PlayoutConfig) -> Result<String, ServiceError> {
    let url = config.output.stream_url.trim();
    if url.is_empty() {
        Err(ServiceError::Conflict(
            "stream output URL must not be empty".to_string(),
        ))
    } else {
        Ok(url.to_string())
    }
}

fn hls_playlist_path(config: &PlayoutConfig) -> Result<PathBuf, ServiceError> {
    let playlist_name = config.output.hls_playlist_name.trim();
    let relative_path = format!("live/{playlist_name}.m3u8");
    let (path, _, _) = norm_abs_path(&config.channel.public, &relative_path)?;
    let parent = path.parent().ok_or_else(|| {
        ServiceError::Conflict("HLS playlist path must include a parent directory".to_string())
    })?;
    if !parent.is_dir() {
        std::fs::create_dir_all(parent)?;
    }

    Ok(path)
}

/// Play one source in real time without external audio or logo fades, as
/// scheduled events do. An empty source plays black and silence.
pub(crate) async fn play_plain(
    playout: &AsyncPlayout,
    config: &PlayoutConfig,
    source: &str,
    duration: f64,
) -> Result<ClipResult, ServiceError> {
    play_plain_from(playout, config, source, 0.0, duration, false).await
}

/// Like [`play_plain`], starting `seek` seconds into the source and playing
/// `duration` seconds from there. A commercial keeps the logo off.
pub(crate) async fn play_plain_from(
    playout: &AsyncPlayout,
    config: &PlayoutConfig,
    source: &str,
    seek: f64,
    duration: f64,
    commercial: bool,
) -> Result<ClipResult, ServiceError> {
    playout
        .play_with_timing_logo_fade_rate_and_audio(
            source.to_string(),
            (seek > 0.0).then_some(seek),
            Some(duration),
            None,
            subtitle_media_path(config, source),
            {
                reset_clip_graphics(playout, config).await;

                LogoFade {
                    hidden: commercial,
                    ..LogoFade::default()
                }
            },
            1.0,
        )
        .await
        .map_err(engine_error)
}

fn playout_duration(node: &Media) -> Option<f64> {
    (node.out > node.seek).then_some(node.out - node.seek)
}

/// The whole cause chain: "failed to generate fallback" alone hides why.
fn engine_error(error: impl fmt::Display) -> ServiceError {
    ServiceError::Conflict(format!("{error:#}"))
}

fn request_shutdown(shutdown: &CancellationToken) {
    shutdown.cancel();
}

#[cfg(test)]
mod tests {
    use super::{
        SLOW_SWITCH, SwitchTimer, hls_rate_correction, playout_duration, recording_config,
        request_shutdown,
    };
    use crate::player::utils::Media;
    use crate::utils::config::{OutputMode, PlayoutConfig, RecordingSource};
    use tokio_util::sync::CancellationToken;

    #[test]
    fn switch_timer_names_each_step_in_order() {
        let mut timer = SwitchTimer::start();
        timer.mark("video marks read");
        std::thread::sleep(std::time::Duration::from_millis(20));
        timer.mark("clip graphics reset");

        let summary = timer.summary();
        let marks = summary.find("video marks read ").unwrap();
        let graphics = summary.find("clip graphics reset ").unwrap();
        assert!(marks < graphics, "{summary}");
        assert!(timer.steps[1].1 >= std::time::Duration::from_millis(20));
        assert!(timer.started.elapsed() < SLOW_SWITCH * 60);
    }

    fn recording_test_config(mode: OutputMode, source: RecordingSource) -> PlayoutConfig {
        let mut config = PlayoutConfig::default();
        config.general.channel_id = 1;
        config.output.id = 3;
        config.output.mode = mode;
        config.output.width = 1280;
        config.output.height = 720;
        config.recording.enable = true;
        config.recording.source = source;
        config.recording.source_output_id = Some(3);
        config.recording.path = "/tmp/recordings".to_string();
        config.recording.segment_duration = 300;
        config.recording.video_codec = "libx264".to_string();
        config.recording.audio_codec = "aac".to_string();
        config.recording.audio_bitrate = 128;
        config
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn startup_graphics_wait_for_authored_edits_and_do_not_resurrect_deleted_models() {
        use crate::{
            db::{handles, models::GraphicsTemplate},
            player::controller::ChannelManager,
            utils::system::SystemStat,
        };
        use sqlx::sqlite::SqlitePoolOptions;

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        handles::db_migrate(&pool).await.unwrap();
        let root =
            std::env::temp_dir().join(format!("noar-startup-graphics-{}", uuid::Uuid::new_v4()));
        tokio::fs::create_dir_all(&root).await.unwrap();
        let mut config = PlayoutConfig::new(&pool, 1, None).await.unwrap();
        config.channel.storage = root.clone();
        config.storage.path = root.clone();
        let shutdown = CancellationToken::new();
        let manager = ChannelManager::new(
            pool.clone(),
            handles::select_channel(&pool, &1).await.unwrap(),
            config,
            shutdown.clone(),
            SystemStat::new(),
        )
        .await
        .unwrap();
        let id = handles::insert_graphics_template(
            &pool,
            &GraphicsTemplate {
                channel_id: 1,
                name: "Deleted before startup snapshot".to_string(),
                always_on: Some(true),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let edit = manager.graphics_takes.begin_edit().await;
        let startup = super::load_startup_graphics(&manager);
        tokio::pin!(startup);
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(10), &mut startup)
                .await
                .is_err(),
            "startup must acquire the same publication lock as authoring"
        );
        handles::delete_graphics_template(&pool, 1, id)
            .await
            .unwrap();
        drop(edit);
        let (_, running) = startup.await.unwrap();
        assert_eq!(manager.graphics_control.persistent_visible(id as u64), None);
        drop(running);
        shutdown.cancel();
        tokio::fs::remove_dir_all(root).await.unwrap();
    }

    #[test]
    fn full_placeholder_keeps_explicit_duration() {
        let node = Media {
            out: 12.0,
            duration: 12.0,
            is_placeholder: true,
            ..Media::default()
        };

        assert_eq!(playout_duration(&node), Some(12.0));
    }

    #[test]
    fn shorter_placeholder_slot_is_trimmed() {
        let node = Media {
            out: 5.0,
            duration: 12.0,
            is_placeholder: true,
            ..Media::default()
        };

        assert_eq!(playout_duration(&node), Some(5.0));
    }

    #[test]
    fn regular_clip_keeps_loop_duration() {
        let node = Media {
            out: 20.0,
            duration: 12.0,
            ..Media::default()
        };

        assert_eq!(playout_duration(&node), Some(20.0));
    }

    #[test]
    fn hls_rate_correction_slows_down_when_playout_is_early() {
        assert!(hls_rate_correction(1.0, 300.0) < 1.0);
    }

    #[test]
    fn hls_rate_correction_speeds_up_when_playout_is_late() {
        assert!(hls_rate_correction(-1.0, 300.0) > 1.0);
    }

    #[test]
    fn hls_rate_correction_ignores_tiny_delta() {
        assert_eq!(hls_rate_correction(0.05, 300.0), 1.0);
    }

    #[test]
    fn hls_rate_correction_is_clamped() {
        assert_eq!(hls_rate_correction(-10.0, 50.0), 1.02);
        assert_eq!(hls_rate_correction(10.0, 50.0), 0.98);
    }

    #[test]
    fn hls_rate_correction_ignores_delta_larger_than_clip() {
        assert_eq!(hls_rate_correction(-645.505, 300.0), 1.0);
        assert_eq!(hls_rate_correction(645.505, 300.0), 1.0);
    }

    #[test]
    fn desktop_stop_requests_process_shutdown() {
        let shutdown = CancellationToken::new();

        request_shutdown(&shutdown);

        assert!(shutdown.is_cancelled());
    }

    #[test]
    fn desktop_override_disables_stream_copy_recording() {
        let config = recording_test_config(OutputMode::Desktop, RecordingSource::Stream);

        assert!(recording_config(&config).unwrap().is_none());
    }

    #[test]
    fn desktop_override_disables_hls_variant_recording() {
        let config = recording_test_config(OutputMode::Desktop, RecordingSource::HlsVariant);

        assert!(recording_config(&config).unwrap().is_none());
    }

    #[test]
    fn desktop_override_keeps_dedicated_recording_encode() {
        let config = recording_test_config(OutputMode::Desktop, RecordingSource::Encode);

        let recording = recording_config(&config).unwrap().unwrap();
        assert!(recording.encode.is_some());
    }

    #[test]
    fn inactive_copy_source_disables_recording() {
        let mut config = recording_test_config(OutputMode::Stream, RecordingSource::Stream);
        config.recording.source_output_id = Some(2);

        assert!(recording_config(&config).unwrap().is_none());
    }
}
