use crate::*;

pub fn should_run_auto_sleep(now_ts: i64, last_run_ts: Option<i64>, window: &TimeWindow) -> bool {
    let hr = local_hour(now_ts);
    if !in_quiet_hours(hr, window.start_hour, window.end_hour) {
        return false;
    }
    last_run_ts
        .map(|prev| now_ts.saturating_sub(prev) >= 20 * 3600)
        .unwrap_or(true)
}

pub(crate) fn sync_active_poke_fields(p: &mut AttentionProcessorState) {
    p.running_now = !p.active_pokes.is_empty() || p.queue_draining;
    if let Some(first) = p.active_pokes.first() {
        p.current_poke_id = Some(first.id);
        p.current_poke_title = Some(first.title.clone());
    } else {
        p.current_poke_id = None;
        p.current_poke_title = None;
    }
}

pub(crate) fn try_reserve_attention_slot(
    proc_state: &Arc<parking_lot::RwLock<AttentionProcessorState>>,
    item_id: i64,
    item_title: &str,
    max_slots: usize,
    wants_bot_chat: bool,
    idle_detected: bool,
    idle_reason: &str,
) -> Option<bool> {
    let cap = max_slots.max(1);
    let mut p = proc_state.write();
    if p.active_pokes.iter().any(|r| r.id == item_id) || p.active_pokes.len() >= cap {
        return None;
    }
    let granted_bot_chat = wants_bot_chat && !p.active_pokes.iter().any(|r| r.uses_bot_chat);
    p.active_pokes.push(ActivePokeRun {
        id: item_id,
        title: item_title.to_string(),
        uses_bot_chat: granted_bot_chat,
    });
    p.active_concurrency = cap;
    p.idle_detected = idle_detected;
    p.idle_reason = idle_reason.to_string();
    sync_active_poke_fields(&mut p);
    Some(granted_bot_chat)
}

pub(crate) struct SlotGuard {
    pub(crate) proc_state: Arc<parking_lot::RwLock<AttentionProcessorState>>,
    pub(crate) slot_notify: Arc<Notify>,
    pub(crate) item_id: i64,
}

impl Drop for SlotGuard {
    fn drop(&mut self) {
        {
            let mut p = self.proc_state.write();
            p.active_pokes.retain(|r| r.id != self.item_id);
            sync_active_poke_fields(&mut p);
        }
        self.slot_notify.notify_waiters();
    }
}

pub(crate) struct QueueDrainGuard {
    pub(crate) proc_state: Arc<parking_lot::RwLock<AttentionProcessorState>>,
    pub(crate) slot_notify: Arc<Notify>,
}

impl Drop for QueueDrainGuard {
    fn drop(&mut self) {
        {
            let mut p = self.proc_state.write();
            p.queue_draining = false;
            sync_active_poke_fields(&mut p);
        }
        self.slot_notify.notify_waiters();
    }
}

pub(crate) const MAX_LIVE_LOG_BYTES: usize = 262_144;

pub(crate) fn append_bounded_log(buf: &mut String, chunk: &str, max_bytes: usize) {
    buf.push_str(chunk);
    if buf.len() > max_bytes {
        let mut drop_idx = buf.len() - max_bytes;
        while drop_idx < buf.len() && !buf.is_char_boundary(drop_idx) {
            drop_idx += 1;
        }
        buf.drain(..drop_idx);
    }
}

pub(crate) fn append_sleep_log(sleep_log: &Arc<parking_lot::RwLock<(String, i64)>>, line: &str) {
    let ts = now_unix_ts();
    let mut g = sleep_log.write();
    append_bounded_log(&mut g.0, line, MAX_LIVE_LOG_BYTES);
    if !line.ends_with('\n') {
        append_bounded_log(&mut g.0, "\n", MAX_LIVE_LOG_BYTES);
    }
    g.1 = ts;
}

pub(crate) fn reset_sleep_log(sleep_log: &Arc<parking_lot::RwLock<(String, i64)>>, header: &str) {
    let ts = now_unix_ts();
    let mut g = sleep_log.write();
    g.0.clear();
    append_bounded_log(&mut g.0, header, MAX_LIVE_LOG_BYTES);
    if !header.ends_with('\n') {
        append_bounded_log(&mut g.0, "\n", MAX_LIVE_LOG_BYTES);
    }
    g.1 = ts;
}

pub(crate) async fn dispatch_and_log_poke(
    item: &locira_core::types::AttentionItem,
    task_cfg: &locira_core::config::AttentionSection,
    poke_logs: &Arc<parking_lot::RwLock<HashMap<i64, (String, i64)>>>,
    store: &DualBrainStore,
) -> locira_core::types::AttentionDispatchResult {
    let item_id = item.id;
    let log_dir = store.locira_home.join("logs");
    let home_str = store.locira_home.to_string_lossy().into_owned();
    let mut extra_env = vec![
        ("LOCIRA_HOME".to_string(), home_str.clone()),
        ("LOCIRA_HOME_OVERRIDE".to_string(), home_str),
    ];
    if let Some(ref pdir) = store.project_dir {
        let proot = if pdir.file_name().and_then(|s| s.to_str()) == Some(".locira") {
            pdir.parent().unwrap_or(pdir)
        } else {
            pdir.as_path()
        };
        let pstr = proot.to_string_lossy().into_owned();
        extra_env.push(("LOCIRA_PROJECT_ROOT".to_string(), pstr.clone()));
        extra_env.push(("LOCIRA_PROJECT_ROOT_OVERRIDE".to_string(), pstr));
    }
    let start_hdr = format!(
        "[Started #{} · executor={}] {}\n\n",
        item.id, task_cfg.executor, item.title
    );
    {
        let mut g = poke_logs.write();
        g.insert(item_id, (start_hdr, now_unix_ts()));
    }
    let logs_cb = poke_logs.clone();
    let cb: Arc<dyn Fn(&str) + Send + Sync> = Arc::new(move |chunk: &str| {
        let mut g = logs_cb.write();
        let entry = g.entry(item_id).or_insert_with(|| (String::new(), 0));
        append_bounded_log(&mut entry.0, chunk, MAX_LIVE_LOG_BYTES);
        entry.1 = now_unix_ts();
    });
    let res =
        dispatch_poke_with_log_and_env(item, task_cfg, false, Some(cb), Some(&extra_env)).await;
    let snapshot = {
        let mut g = poke_logs.write();
        let entry = g.entry(item_id).or_insert_with(|| (String::new(), 0));
        let footer = match &res.error {
            Some(err) => format!("\n[Finished: launched={}, error={}]\n", res.launched, err),
            None => format!("\n[Finished: launched={}, ok]\n", res.launched),
        };
        append_bounded_log(&mut entry.0, &footer, MAX_LIVE_LOG_BYTES);
        entry.1 = now_unix_ts();
        entry.0.clone()
    };
    if std::fs::create_dir_all(&log_dir).is_ok() {
        let tmp = log_dir.join(format!("poke-{item_id}.log.tmp"));
        let dst = log_dir.join(format!("poke-{item_id}.log"));
        if std::fs::write(&tmp, snapshot.as_bytes()).is_ok() {
            let _ = std::fs::rename(&tmp, &dst);
        }
    }
    res
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_attention_batch(
    store: Arc<DualBrainStore>,
    telemetry_sink: Arc<dyn TelemetrySink>,
    proc_state: Arc<parking_lot::RwLock<AttentionProcessorState>>,
    poke_logs: Arc<parking_lot::RwLock<HashMap<i64, (String, i64)>>>,
    slot_notify: Arc<Notify>,
    sleep_running: Arc<AtomicBool>,
    last_activity_at: Arc<AtomicI64>,
    limit: usize,
    ignore_quiet_hours: bool,
    specific_poke_id: Option<i64>,
    manual_queue: bool,
    layer_filter: AttentionLayerFilter,
) -> usize {
    let now_ts = now_unix_ts();
    let (att_cfg, cur_cfg) = {
        let guard = store.config.read();
        (guard.attention.clone(), guard.curiosity.clone())
    };
    let (idle_detected, idle_reason) = detect_system_idle(
        &user_home_dir(),
        sleep_running.load(Ordering::Relaxed),
        last_activity_at.load(Ordering::Relaxed),
        now_ts,
    );
    let eff_concurrency = if manual_queue || specific_poke_id.is_some() {
        att_cfg
            .idle_max_concurrent
            .max(att_cfg.max_concurrent)
            .clamp(1, 8)
    } else {
        effective_attention_concurrency(&att_cfg, idle_detected, false)
    };

    let _drain_guard = if specific_poke_id.is_none() {
        let mut p = proc_state.write();
        if p.queue_draining {
            return 0;
        }
        p.queue_draining = true;
        p.active_concurrency = eff_concurrency;
        p.idle_detected = idle_detected;
        p.idle_reason = idle_reason.clone();
        sync_active_poke_fields(&mut p);
        Some(QueueDrainGuard {
            proc_state: proc_state.clone(),
            slot_notify: slot_notify.clone(),
        })
    } else {
        None
    };

    if specific_poke_id.is_none() {
        let _ = store.scan_attention_pokes();
    }
    let default_aut = AutonomyLevel::from_str(&att_cfg.default_autonomy);

    let effective_limit = if specific_poke_id.is_some() {
        1
    } else if manual_queue {
        limit.clamp(1, 200)
    } else {
        limit.clamp(1, 20)
    };
    let due: Vec<_> = if let Some(target_id) = specific_poke_id {
        store
            .get_attention_poke(target_id)
            .ok()
            .flatten()
            .into_iter()
            .filter(|it| it.status != AttentionStatus::Done)
            .collect()
    } else if manual_queue {
        store
            .queued_attention_pokes(effective_limit)
            .unwrap_or_default()
            .into_iter()
            .filter(|it| layer_filter.matches(it))
            .collect()
    } else {
        store
            .pending_attention_pokes(effective_limit, !ignore_quiet_hours, false)
            .unwrap_or_default()
            .into_iter()
            .filter(|it| layer_filter.matches(it))
            .collect()
    };

    let has_urgent_non_curiosity = due.iter().any(|it| {
        !matches!(
            it.kind,
            AttentionKind::CuriosityGap | AttentionKind::DiscoveryShare
        )
    });

    let mut handled = 0usize;
    let mut dispatched = 0usize;
    let mut last_msg = String::new();
    let mut auto_items = Vec::new();

    for mut item in due.into_iter().take(effective_limit) {
        if specific_poke_id.is_some()
            && item.kind != AttentionKind::DiscoveryShare
            && item.autonomy.unwrap_or(default_aut) == AutonomyLevel::Notify
        {
            item.autonomy = Some(AutonomyLevel::Propose);
        }
        let eff_autonomy = item.autonomy.unwrap_or(default_aut);
        if !manual_queue
            && specific_poke_id.is_none()
            && item.kind == AttentionKind::CuriosityGap
            && cur_cfg.idle_only
            && has_urgent_non_curiosity
        {
            continue;
        }

        let item_should_auto = att_cfg.executor != "none"
            && !att_cfg.executor.trim().is_empty()
            && ((specific_poke_id.is_some() && item.kind != AttentionKind::DiscoveryShare)
                || (eff_autonomy != AutonomyLevel::Notify
                    && item.kind != AttentionKind::DiscoveryShare));

        telemetry_sink
            .emit(TelemetryEvent::AttentionPoke {
                poke_id: item.id,
                kind: item.kind.as_str().to_string(),
                title: item.title.clone(),
                score: item.score,
                autonomy: eff_autonomy.as_str().to_string(),
            })
            .await;

        if item.kind == AttentionKind::CuriosityGap {
            telemetry_sink
                .emit(TelemetryEvent::CuriositySpark {
                    poke_id: item.id,
                    source_item_id: item.source_item_id,
                    title: item.title.clone(),
                    depth: 0,
                })
                .await;
        }

        if item_should_auto {
            auto_items.push(item);
        } else {
            {
                let mut p = proc_state.write();
                if p.active_pokes.is_empty() {
                    p.current_poke_id = Some(item.id);
                    p.current_poke_title = Some(item.title.clone());
                }
            }
            let _ = store.mark_attention_poked(item.id);
            handled += 1;
            last_msg = format!("Notified #{}: {}", item.id, item.title);
        }
    }

    if !auto_items.is_empty() {
        let force_in_flight = manual_queue || specific_poke_id.is_some();
        let wants_bot_chat = att_cfg.executor == "hermes"
            && att_cfg.hermes_desktop
            && att_cfg
                .hermes_session_mode
                .trim()
                .eq_ignore_ascii_case("bot_chat");
        let mut join_set = JoinSet::new();
        for item in auto_items {
            let granted_bot_chat = loop {
                let notified = slot_notify.notified();
                tokio::pin!(notified);
                notified.as_mut().enable();
                if proc_state
                    .read()
                    .active_pokes
                    .iter()
                    .any(|r| r.id == item.id)
                {
                    break None;
                }
                if let Some(granted) = try_reserve_attention_slot(
                    &proc_state,
                    item.id,
                    &item.title,
                    eff_concurrency,
                    wants_bot_chat,
                    idle_detected,
                    &idle_reason,
                ) {
                    break Some(granted);
                }
                notified.await;
            };
            let Some(granted_bot_chat) = granted_bot_chat else {
                continue;
            };
            let store_task = store.clone();
            let proc_task = proc_state.clone();
            let poke_logs_task = poke_logs.clone();
            let slot_notify_task = slot_notify.clone();
            let mut task_cfg = att_cfg.clone();
            if wants_bot_chat && !granted_bot_chat {
                task_cfg.hermes_session_mode = "per_poke".into();
            }
            join_set.spawn(async move {
                let _slot_guard = SlotGuard {
                    proc_state: proc_task,
                    slot_notify: slot_notify_task,
                    item_id: item.id,
                };
                if let Ok(true) =
                    store_task.mark_attention_in_flight_with_options(item.id, force_in_flight)
                {
                    let res =
                        dispatch_and_log_poke(&item, &task_cfg, &poke_logs_task, &store_task)
                            .await;
                    let _ = store_task.finish_attention_dispatch(item.id, &res);
                    Some((item.id, item.title, res))
                } else {
                    None
                }
            });
        }

        let mut dispatch_errors = 0usize;
        let mut last_ok_msg = String::new();
        while let Some(joined) = join_set.join_next().await {
            if let Ok(Some((poke_id, poke_title, res))) = joined {
                handled += 1;
                if res.launched {
                    dispatched += 1;
                    let desktop_note = if att_cfg.executor == "hermes" && att_cfg.hermes_desktop {
                        if att_cfg.hermes_session_mode.trim().eq_ignore_ascii_case("bot_chat") {
                            " (streamed in Bot Chat in Hermes Desktop)"
                        } else {
                            " (streamed in Hermes Desktop sidebar)"
                        }
                    } else {
                        ""
                    };
                    last_ok_msg = format!(
                        "Dispatched #{} via {}{}: {}",
                        poke_id, res.executor, desktop_note, poke_title
                    );
                } else {
                    dispatch_errors += 1;
                    last_msg = format!(
                        "Dispatch error on #{}: {}",
                        poke_id,
                        res.error.unwrap_or_else(|| "unknown error".into())
                    );
                }
            }
        }
        if dispatched > 1 {
            last_msg = format!(
                "Dispatched {dispatched} messages in parallel ({}): {}",
                att_cfg.executor,
                if dispatch_errors > 0 {
                    format!("{dispatch_errors} error(s)")
                } else {
                    idle_reason
                }
            );
        } else if !last_ok_msg.is_empty() && dispatch_errors == 0 {
            last_msg = last_ok_msg;
        }
    }

    let done_ts = now_unix_ts();
    {
        let mut p = proc_state.write();
        p.last_tick_at = Some(done_ts);
        p.processed_total += dispatched as u64;
        if !last_msg.is_empty() {
            p.last_summary = last_msg;
        } else if handled == 0 {
            p.last_summary = "No due Attention messages matched right now.".into();
        }
    }
    handled
}

pub async fn serve(host: &str, port: u16, state: AppState) -> Result<()> {
    serve_with_options(host, port, state, ServeOptions::default()).await
}

pub async fn serve_with_options(
    host: &str,
    port: u16,
    state: AppState,
    opts: ServeOptions,
) -> Result<()> {
    let locira_home = state.store.locira_home.clone();
    let is_loopback_bind = matches!(host, "127.0.0.1" | "localhost" | "::1");
    let lan_enabled = opts.lan || opts.tls || !is_loopback_bind;
    let bind_host = if opts.lan && is_loopback_bind {
        "0.0.0.0"
    } else {
        host
    };
    let srv = ServerState::with_auth(state.clone(), lan_enabled, opts.tls);
    let app = build_router_from_server(srv.clone());
    let mut listener = None;
    let mut last_err = None;
    for offset in 0..=20u16 {
        let candidate_port = port.saturating_add(offset);
        let addr: SocketAddr = format!("{bind_host}:{candidate_port}").parse()?;
        match tokio::net::TcpListener::bind(addr).await {
            Ok(l) => {
                listener = Some(l);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                last_err = Some(e);
            }
            Err(e) => return Err(e.into()),
        }
    }
    let listener = match listener {
        Some(l) => l,
        None => {
            return Err(last_err
                .map(anyhow::Error::from)
                .unwrap_or_else(|| anyhow::anyhow!("Unable to bind port {port}..={}", port + 20)));
        }
    };
    let actual_addr = listener.local_addr()?;
    let connect_host = if actual_addr.ip().is_unspecified() {
        "127.0.0.1".to_string()
    } else {
        actual_addr.ip().to_string()
    };
    let connect_addr = format!("{connect_host}:{}", actual_addr.port());
    let runtime_info = json!({
        "url": format!("http://{connect_addr}"),
        "port": actual_addr.port(),
        "telemetry_url": format!("http://{connect_addr}/v1/telemetry/event"),
        "mcp_url": format!("http://{connect_addr}/mcp"),
        "proxy_token": srv.auth.proxy_token,
        "pid": std::process::id(),
    });
    if let Ok(()) = std::fs::create_dir_all(&locira_home) {
        let tmp_rt = locira_home.join("ui-runtime.json.tmp");
        let rt_path = locira_home.join("ui-runtime.json");
        if let Ok(raw) = serde_json::to_string_pretty(&runtime_info) {
            if std::fs::write(&tmp_rt, raw).is_ok() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&tmp_rt, std::fs::Permissions::from_mode(0o600));
                }
                let _ = std::fs::rename(&tmp_rt, &rt_path);
            }
        }
    }

    let mut tls_bound_port: Option<u16> = None;
    let lan_ips = if lan_enabled || opts.tls {
        auth::detect_lan_ips()
    } else {
        Vec::new()
    };

    if opts.tls {
        let artifacts = tls::ensure_self_signed_tls(&locira_home, &lan_ips)?;
        let mut tls_listener = None;
        for offset in 0..=20u16 {
            let candidate = opts.tls_port.saturating_add(offset);
            let addr: SocketAddr = format!("0.0.0.0:{candidate}").parse()?;
            if let Ok(l) = tokio::net::TcpListener::bind(addr).await {
                tls_listener = Some(l);
                break;
            }
        }
        if let Some(tl) = tls_listener {
            let tport = tl.local_addr()?.port();
            tls_bound_port = Some(tport);
            for ip in &lan_ips {
                srv.auth.allow_lan_host(&ip.to_string(), actual_addr.port(), Some(tport));
            }
            if !is_loopback_bind {
                srv.auth.allow_lan_host(bind_host, actual_addr.port(), Some(tport));
            }
            let tls_app = app.clone();
            let tls_cfg = artifacts.server_config.clone();
            tokio::spawn(async move {
                if let Err(e) = tls::serve_tls_listener(tl, tls_cfg, tls_app).await {
                    tracing::error!("TLS server exited: {e}");
                }
            });
            for ip in &lan_ips {
                println!("Locira Quest 3 WebXR HTTPS listening on https://{ip}:{tport}");
            }
            println!(
                "TLS cert SHA-256 fingerprint: {}",
                artifacts.fingerprint_sha256
            );
        }
    } else if lan_enabled {
        for ip in &lan_ips {
            srv.auth.allow_lan_host(&ip.to_string(), actual_addr.port(), None);
        }
        if !is_loopback_bind {
            srv.auth.allow_lan_host(bind_host, actual_addr.port(), None);
        }
    }

    if lan_enabled {
        let (code, _) = srv.auth.issue_pairing_code();
        println!("LAN device pairing code (valid 5m): {code}");
        println!(
            "Tip (USB Quest 3, zero-cert & zero LAN exposure): adb reverse tcp:{0} tcp:{0} -> http://localhost:{0}",
            actual_addr.port()
        );
    }

    let _ = tls_bound_port;
    println!("Locira 3D Living Brain UI & API listening on http://{actual_addr}");
    tracing::info!("Locira 3D Living Brain UI & API listening on http://{actual_addr}");
    let _ = state.store.recover_stale_in_flight_pokes();

    // Background Attention Layer Ticker: wakes on interval OR immediately when settings change,
    // scans time-bound items / stalled projects / unresolved failure records / curiosity gaps,
    // pulses connected 3D Brain UIs, and dispatches autonomous executors when enabled.
    let srv_tick = srv.clone();
    tokio::spawn(async move {
        loop {
            let (att_enabled, sleep_s, max_per_tick, ignore_quiet) = {
                let guard = srv_tick.default.store.config.read();
                (
                    guard.attention.enabled,
                    guard.attention.tick_secs.clamp(30, 86400),
                    guard.attention.max_per_tick.clamp(1, 20),
                    guard.attention.ignore_quiet_hours,
                )
            };
            tokio::select! {
                _ = tokio::time::sleep(std::time::Duration::from_secs(sleep_s)) => {}
                _ = srv_tick.attention_wake.notified() => {}
            }

            let (att_enabled_now, max_now, ignore_now) = {
                let guard = srv_tick.default.store.config.read();
                (
                    guard.attention.enabled,
                    guard.attention.max_per_tick.clamp(1, 20),
                    guard.attention.ignore_quiet_hours,
                )
            };
            let _ = (att_enabled, max_per_tick, ignore_quiet);
            if !att_enabled_now {
                continue;
            }
            let _ = run_attention_batch(
                srv_tick.default.store.clone(),
                srv_tick.default.telemetry_sink.clone(),
                srv_tick.attention_proc.clone(),
                srv_tick.poke_logs.clone(),
                srv_tick.attention_slot_notify.clone(),
                srv_tick.sleep_running.clone(),
                srv_tick.last_activity_at.clone(),
                max_now,
                ignore_now,
                None,
                false,
                AttentionLayerFilter::all(),
            )
            .await;
        }
    });

    // Background Ambient Learner Watcher: passively discovers local agent transcripts
    // (including optional Callosa transcripts), scrubs secrets strictly first, distills
    // high-signal M4 corrections & M10 lookups into compact offline cards, and deduplicates/links.
    let amb_srv = srv.clone();
    tokio::spawn(async move {
        loop {
            let (enabled, poll_secs, sources, exclude_paths) = {
                let guard = amb_srv.default.store.config.read();
                (
                    guard.ambient.enabled,
                    guard.ambient.poll_secs.clamp(3, 3600),
                    guard.ambient.sources.clone(),
                    guard.ambient.exclude_paths.clone(),
                )
            };
            if !enabled {
                tokio::select! {
                    _ = tokio::time::sleep(std::time::Duration::from_secs(30)) => {}
                    _ = amb_srv.ambient_wake.notified() => {}
                }
                continue;
            }
            let files = locira_core::ambient::discover_transcript_files(
                &user_home_dir(),
                &sources,
                &exclude_paths,
            );
            if !files.is_empty() {
                let store = amb_srv.default.store.clone();
                let researcher = amb_srv.default.researcher.clone();
                let infer = researcher.infer.clone();
                match store
                    .run_ambient_watch_once(Some(researcher.as_ref()), infer.as_ref(), &files, false)
                    .await
                {
                    Ok(sum) if sum.stored > 0 || sum.superseded > 0 || sum.deduplicated > 0 => {
                        tracing::info!(
                            "Ambient learner tick: scanned={} extracted={} stored={} superseded={} dedup={} links={}",
                            sum.files_scanned,
                            sum.extracted,
                            sum.stored,
                            sum.superseded,
                            sum.deduplicated,
                            sum.links_created
                        );
                    }
                    Err(e) => {
                        tracing::warn!("Ambient learner tick failed: {e}");
                    }
                    _ => {}
                }
            }
            tokio::select! {
                _ = tokio::time::sleep(std::time::Duration::from_secs(poll_secs)) => {}
                _ = amb_srv.ambient_wake.notified() => {}
            }
        }
    });

    // Automatic Nightly Sleep & Dreaming Scheduler: checks every 300s and runs once per >=20h inside sleep.window,
    // sweeping every registered Permanent Brain AND every registered Project Brain.
    let sleep_srv = srv.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(300)).await;
            let (sleep_cfg, cur_cfg) = {
                let guard = sleep_srv.default.store.config.read();
                (guard.sleep.clone(), guard.curiosity.clone())
            };
            if !(sleep_cfg.is_llm_enabled() || (cur_cfg.enabled && cur_cfg.dream_in_sleep)) {
                continue;
            }
            let now_ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let last_ts = sleep_srv.default.store.get_meta_i64("last_auto_sleep_at");
            if !should_run_auto_sleep(now_ts, last_ts, &sleep_cfg.window) {
                continue;
            }
            if sleep_srv
                .sleep_running
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
            {
                continue;
            }
            let _guard = BoolResetGuard(sleep_srv.sleep_running.clone());
            let _ = sleep_srv.default.store.set_meta_i64("last_auto_sleep_at", now_ts);
            reset_sleep_log(
                &sleep_srv.sleep_log,
                "[Auto-Sleep] Overnight sleep sweep started across registered brains & projects...",
            );
            let reg = load_or_init_registry(&sleep_srv.primary_home).unwrap_or_default();
            let active_ids = reg.normalized_active_brains();
            let active_entries: Vec<BrainEntry> = reg
                .brains
                .iter()
                .filter(|e| active_ids.iter().any(|id| id == &e.id))
                .cloned()
                .collect();
            let skipped_inactive = reg.brains.len().saturating_sub(active_entries.len());
            if active_entries.is_empty() {
                append_sleep_log(
                    &sleep_srv.sleep_log,
                    "[Auto-Sleep] Sweeping default core brain (no other active brains configured).",
                );
                let (_, _, _) = sleep_brain_and_projects(
                    &sleep_srv,
                    "core",
                    sleep_srv.default.store.clone(),
                    sleep_srv.default.researcher.clone(),
                )
                .await;
            } else {
                let names: Vec<String> = active_entries.iter().map(|e| e.name.clone()).collect();
                append_sleep_log(
                    &sleep_srv.sleep_log,
                    &format!(
                        "[Auto-Sleep] Sweeping {} active brain(s) ({}); skipping {} inactive brain(s).",
                        active_entries.len(),
                        names.join(", "),
                        skipped_inactive
                    ),
                );
                for entry in active_entries {
                    if let Some((b_store, b_res)) = sleep_srv.resolve_base_for_entry(&entry) {
                        let (_, _, _) = sleep_brain_and_projects(&sleep_srv, &entry.id, b_store, b_res).await;
                    }
                }
            }
            append_sleep_log(&sleep_srv.sleep_log, "[Auto-Sleep] Sweep complete.");
        }
    });

    // Live DB Sync Watcher: polls SQLite every 2s while a browser WebSocket client is connected so
    // external CLI / stdio MCP / Hermes writes and recalls appear automatically with zero page refresh.
    let db_srv = srv.clone();
    tokio::spawn(async move {
        use std::collections::VecDeque;
        let mut rx_seen = db_srv.default.telemetry_tx.subscribe();
        let mut seen_recalls: VecDeque<String> = VecDeque::with_capacity(256);
        let mut seen_items: VecDeque<String> = VecDeque::with_capacity(512);
        let mut baselines: HashMap<
            (PathBuf, Option<PathBuf>),
            (usize, Option<(StoreTarget, i64, String)>, Option<String>),
        > = HashMap::new();

        fn remember_seen<T: PartialEq>(q: &mut VecDeque<T>, val: T) {
            if !q.contains(&val) {
                if q.len() >= 512 {
                    q.pop_front();
                }
                q.push_back(val);
            }
        }

        loop {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;

            // Drain any telemetry already broadcast through WebSocket so we never double-emit.
            loop {
                match rx_seen.try_recv() {
                    Ok(raw) => {
                        if let Ok(ev) = serde_json::from_str::<TelemetryEvent>(&raw) {
                            match ev {
                                TelemetryEvent::RecallStart { recall_id, .. }
                                | TelemetryEvent::BriefReady { recall_id, .. } => {
                                    remember_seen(&mut seen_recalls, recall_id);
                                }
                                TelemetryEvent::MemoryCreated {
                                    item_id,
                                    brain_id,
                                    item_uid,
                                    store_target,
                                    project_uid,
                                    ..
                                } => {
                                    if let Some(uid) = item_uid {
                                        remember_seen(&mut seen_items, uid);
                                    }
                                    let comp = format!(
                                        "{}:{}:{}:{}",
                                        brain_id.as_deref().unwrap_or("core"),
                                        store_target.as_deref().unwrap_or("unknown"),
                                        project_uid.as_deref().unwrap_or(""),
                                        item_id
                                    );
                                    remember_seen(&mut seen_items, comp);
                                }
                                _ => {}
                            }
                        }
                    }
                    Err(broadcast::error::TryRecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }

            let mut stores: Vec<Arc<DualBrainStore>> = vec![db_srv.default.store.clone()];
            let push_unique_store =
                |stores: &mut Vec<Arc<DualBrainStore>>, cand: Arc<DualBrainStore>| {
                    if !stores.iter().any(|s| {
                        s.locira_home == cand.locira_home && s.project_dir == cand.project_dir
                    }) {
                        stores.push(cand);
                    }
                };
            {
                let cache_guard = db_srv.cache.read();
                for cached in cache_guard.values() {
                    push_unique_store(&mut stores, cached.store.clone());
                }
            }
            if let Ok(reg) = load_or_init_registry(&db_srv.primary_home) {
                let active_ids = reg.normalized_active_brains();
                for entry in reg.brains {
                    if active_ids.iter().any(|id| id == &entry.id) {
                        if let Some((b_store, _)) = db_srv.resolve_base_for_entry(&entry) {
                            push_unique_store(&mut stores, b_store);
                        }
                    }
                }
            }

            let has_clients = db_srv.default.telemetry_tx.receiver_count() > 1;
            for st in stores {
                let st_bg = st.clone();
                let Ok((total_items, newest_item, latest_recall_id)) =
                    tokio::task::spawn_blocking(move || st_bg.live_change_snapshot()).await
                else {
                    continue;
                };
                let newest_key = newest_item
                    .as_ref()
                    .map(|(target, id, uid, _, _)| (*target, *id, uid.clone()));
                let key = (st.locira_home.clone(), st.project_dir.clone());

                let Some((prev_total, prev_newest_key, prev_recall)) = baselines.get(&key).cloned()
                else {
                    baselines.insert(key, (total_items, newest_key, latest_recall_id));
                    continue;
                };

                baselines.insert(key, (total_items, newest_key.clone(), latest_recall_id.clone()));
                if !has_clients {
                    continue;
                }

                if total_items != prev_total || newest_key != prev_newest_key {
                    let (bid, bname) = resolve_brain_identity(&db_srv.primary_home, &st.locira_home);
                    if let Some((target, item_id, item_uid, brain_region, title)) = newest_item {
                        let proj_uid_str = if target == StoreTarget::Project {
                            st.project_uid.clone()
                        } else {
                            None
                        };
                        let proj_name_str = if target == StoreTarget::Project {
                            st.project_display_name()
                        } else {
                            None
                        };
                        let comp_key = format!(
                            "{}:{}:{}:{}",
                            bid,
                            target.as_str(),
                            proj_uid_str.as_deref().unwrap_or(""),
                            item_id
                        );
                        let already_seen =
                            seen_items.contains(&item_uid) || seen_items.contains(&comp_key);
                        if !already_seen {
                            remember_seen(&mut seen_items, item_uid.clone());
                            remember_seen(&mut seen_items, comp_key);
                            db_srv
                                .default
                                .telemetry_sink
                                .emit(TelemetryEvent::MemoryCreated {
                                    item_id,
                                    brain_region,
                                    title,
                                    brain_id: Some(bid),
                                    brain_name: Some(bname),
                                    item_uid: Some(item_uid),
                                    store_target: Some(target.as_str().to_string()),
                                    project_uid: proj_uid_str,
                                    project_name: proj_name_str,
                                })
                                .await;
                        }
                    } else if total_items < prev_total {
                        db_srv
                            .default
                            .telemetry_sink
                            .emit(TelemetryEvent::MemoryCreated {
                                item_id: 0,
                                brain_region: BrainRegion::Hippocampus,
                                title: "Brain updated".into(),
                                brain_id: Some(bid),
                                brain_name: Some(bname),
                                item_uid: None,
                                store_target: None,
                                project_uid: None,
                                project_name: None,
                            })
                            .await;
                    }
                }

                if let Some(rid) = latest_recall_id {
                    if Some(&rid) != prev_recall.as_ref() && !seen_recalls.contains(&rid) {
                        remember_seen(&mut seen_recalls, rid.clone());
                        let st_tr = st.clone();
                        let rid_q = rid.clone();
                        if let Ok(Ok(Some(trace))) =
                            tokio::task::spawn_blocking(move || st_tr.get_recall_trace(&rid_q))
                                .await
                        {
                            let tel = &db_srv.default.telemetry_sink;
                            tel.emit(TelemetryEvent::RecallStart {
                                recall_id: trace.recall_id.clone(),
                                query: trace.query.clone(),
                                intent: trace.intent.clone(),
                                source: trace.source.clone(),
                            })
                            .await;
                            for ih in &trace.intern_hits {
                                tel.emit(TelemetryEvent::InternHit {
                                    recall_id: trace.recall_id.clone(),
                                    intern: ih.intern.clone(),
                                    color: ih.color.clone(),
                                    node_ids: ih.node_ids.clone(),
                                    t_offset_ms: ih.t_offset_ms,
                                })
                                .await;
                            }
                            if !trace.spreading_edges.is_empty() {
                                tel.emit(TelemetryEvent::SpreadingEdge {
                                    recall_id: trace.recall_id.clone(),
                                    edges: trace.spreading_edges.clone(),
                                })
                                .await;
                            }
                            if !trace.convergence_ids.is_empty() {
                                tel.emit(TelemetryEvent::Convergence {
                                    recall_id: trace.recall_id.clone(),
                                    node_ids: trace.convergence_ids.clone(),
                                    intern_count: trace.intern_hits.len().min(u8::MAX as usize) as u8,
                                })
                                .await;
                            }
                            tel.emit(TelemetryEvent::RerankDone {
                                recall_id: trace.recall_id.clone(),
                                selected_ids: trace.selected_ids.clone(),
                                scores: trace.scores.clone(),
                            })
                            .await;
                            tel.emit(TelemetryEvent::BriefReady {
                                recall_id: trace.recall_id.clone(),
                                total_ms: trace.total_ms,
                                item_count: trace.item_count,
                                query: Some(trace.query.clone()),
                                brief_text: trace.brief_text.clone(),
                            })
                            .await;
                        }
                    }
                }
            }
        }
    });

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}

