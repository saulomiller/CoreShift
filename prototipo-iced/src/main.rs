#![cfg_attr(
    all(target_os = "windows", not(feature = "preview")),
    windows_subsystem = "windows"
)]
mod appearance;
mod art;
mod engine;
mod hardware;
mod model;
mod motion;
#[cfg(feature = "preview")]
mod preview;
mod tray;
mod ui;
use iced::{Size, Subscription, keyboard, window};
use model::Msg;
use std::sync::Arc;
use ui::Interface;

// Executa comandos bloqueantes (WinGet, netsh, DNS, PowerShell) em thread dedicada
// para nunca travar o UiExecutor nem atrasar o tick de restauração do desktop.
fn run_blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> impl Future<Output = T> {
    async move {
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        let _ = std::thread::Builder::new()
            .name("coreshift-bg".into())
            .spawn(move || {
                let _ = tx.send(work());
            });
        rx.await.expect("worker background encerrado")
    }
}

// A simulação só despacha eventos da interface. Um único worker basta porque
// tarefas bloqueantes rodam em `run_blocking`.
struct UiExecutor(iced::futures::executor::ThreadPool);

impl iced::Executor for UiExecutor {
    fn new() -> std::io::Result<Self> {
        iced::futures::executor::ThreadPoolBuilder::new()
            .pool_size(1)
            .create()
            .map(Self)
    }
    fn spawn(&self, future: impl Future<Output = ()> + Send + 'static) {
        self.0.spawn_ok(future);
    }
    fn block_on<T>(&self, future: impl Future<Output = T>) -> T {
        iced::futures::executor::block_on(future)
    }
}

struct WatchFilter {
    monitors: Arc<[coreshift_core::profiles::MonitorId]>,
    listening: bool,
    force_tick: bool,
    catalog: Arc<coreshift_core::profiles::ProfileCatalog>,
}

static WATCH_FILTER: std::sync::OnceLock<std::sync::Mutex<WatchFilter>> =
    std::sync::OnceLock::new();

fn sync_watch_filter(s: &Interface) {
    if !s.core.live_mode {
        return;
    }
    let lock = WATCH_FILTER.get_or_init(|| {
        std::sync::Mutex::new(WatchFilter {
            monitors: Arc::default(),
            listening: false,
            force_tick: false,
            catalog: Arc::new(coreshift_core::profiles::ProfileCatalog::new()),
        })
    });
    if let Ok(mut guard) = lock.lock() {
        guard.listening = s.demo.listening;
        guard.force_tick = s.core.display_test.is_some() || s.core.coordinator.has_pending_work();
        guard.catalog = Arc::new(s.core.build_catalog(&s.demo.profiles));
        guard.monitors = s
            .core
            .hardware
            .monitors
            .iter()
            .map(|m| m.id.clone())
            .collect();
    }
}

fn tick_subscription() -> Subscription<Msg> {
    iced::Subscription::run(tick_stream)
}

fn tick_stream() -> impl iced::futures::Stream<Item = Msg> {
    iced::stream::channel(
        4,
        async move |mut output: iced::futures::channel::mpsc::Sender<Msg>| {
            use iced::futures::SinkExt;
            let (tx, mut rx) = iced::futures::channel::mpsc::channel(4);
            let _ = std::thread::Builder::new()
                .name("coreshift-poll".into())
                .spawn(move || {
                    let mut tx = tx;
                    let mut last_fingerprint = None;
                    #[cfg(windows)]
                    let mut topology =
                        coreshift_windows::display::WinDisplayAdapter.attached_topology_signature();
                    loop {
                        std::thread::sleep(std::time::Duration::from_secs(1));
                        if tx.is_closed() {
                            break;
                        }
                        let (listening, force_tick, catalog, monitors) =
                            match WATCH_FILTER.get().and_then(|m| m.lock().ok()) {
                                Some(g) => (
                                    g.listening,
                                    g.force_tick,
                                    g.catalog.clone(),
                                    g.monitors.clone(),
                                ),
                                None => continue,
                            };
                        #[cfg(windows)]
                        {
                            let next = coreshift_windows::display::WinDisplayAdapter
                                .attached_topology_signature();
                            if next != topology && tx.try_send(Msg::HardwareChanged).is_ok() {
                                topology = next;
                                last_fingerprint = None;
                                continue;
                            }
                        }
                        if !listening && !force_tick {
                            last_fingerprint = None;
                            continue;
                        }
                        if force_tick {
                            last_fingerprint = None;
                            let _ = tx.try_send(Msg::Tick);
                            continue;
                        }
                        // Em monitoramento normal: sonda em background e SÓ acorda a UI (evitando
                        // redesenhar o canvas tiny-skia durante o jogo) quando processos ou modo mudam!
                        #[cfg(windows)]
                        {
                            use coreshift_core::sessions::ProcessProbe;
                            let obs = coreshift_windows::process::WinProcessProbe.observe(&catalog);
                            let modes: Vec<_> = monitors
                                .iter()
                                .map(|id| {
                                    coreshift_windows::display::WinDisplayAdapter
                                        .read_active_mode_fast(id)
                                        .ok()
                                })
                                .collect();
                            let current_fp = (obs, modes);
                            if last_fingerprint.as_ref() == Some(&current_fp) {
                                continue;
                            }
                            if tx.try_send(Msg::Tick).is_ok() {
                                last_fingerprint = Some(current_fp);
                            }
                        }
                        #[cfg(not(windows))]
                        let _ = tx.try_send(Msg::Tick);
                    }
                });
            use iced::futures::StreamExt;
            while let Some(msg) = rx.next().await {
                if output.send(msg).await.is_err() {
                    break;
                }
            }
        },
    )
}

#[cfg(windows)]
fn style_native_window(hwnd: u64) {
    if hwnd == 0 {
        return;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryA(name: *const u8) -> isize;
        fn GetProcAddress(module: isize, name: *const u8) -> *const core::ffi::c_void;
    }
    type DwmSetWindowAttributeFn = unsafe extern "system" fn(
        hwnd: isize,
        dwattribute: u32,
        pvattribute: *const core::ffi::c_void,
        cbattribute: u32,
    ) -> i32;
    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWCP_ROUND: i32 = 2;
    let dark: i32 = 1;
    let corner: i32 = DWMWCP_ROUND;
    // COLORREF usa 0x00BBGGRR -> EDGE #2A2A30 = 0x00302A2A
    let border_color: u32 = 0x0030_2A2A;
    unsafe {
        let module = LoadLibraryA(b"dwmapi.dll\0".as_ptr());
        if module == 0 {
            return;
        }
        let proc = GetProcAddress(module, b"DwmSetWindowAttribute\0".as_ptr());
        if proc.is_null() {
            return;
        }
        let set_attr: DwmSetWindowAttributeFn = std::mem::transmute(proc);
        let h = hwnd as isize;
        let _ = set_attr(
            h,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const dark).cast(),
            std::mem::size_of::<i32>() as u32,
        );
        let _ = set_attr(
            h,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const corner).cast(),
            std::mem::size_of::<i32>() as u32,
        );
        let _ = set_attr(
            h,
            DWMWA_BORDER_COLOR,
            (&raw const border_color).cast(),
            std::mem::size_of::<u32>() as u32,
        );
    }
}

fn events(s: &Interface) -> Subscription<Msg> {
    let keys = keyboard::listen().filter_map(|e| match e {
        keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Escape),
            ..
        } => Some(Msg::Cancel),
        keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Tab),
            modifiers,
            ..
        } => Some(Msg::Tab(modifiers.shift())),
        _ => None,
    });
    let mut subs = vec![
        keys,
        window::open_events().map(Msg::WindowOpened),
        window::resize_events().map(|(id, _)| Msg::WindowResized(id)),
        window::close_requests().map(Msg::WindowClose),
        tray::subscription().map(Msg::Tray),
    ];
    if s.core.live_mode {
        subs.push(tick_subscription());
    }
    Subscription::batch(subs)
}
fn dispatch(s: &mut Interface, m: Msg) -> iced::Task<Msg> {
    use iced::widget::operation;
    match m {
        Msg::OpenLogsFolder => {
            crate::engine::open_logs_folder();
            return iced::Task::none();
        }
        Msg::Monitor(false) if s.core.live_mode => {
            s.demo.change(Msg::Monitor(false));
            s.core.pause_monitoring();
            s.demo.note = "Monitoramento pausado.".into();
            sync_watch_filter(s);
            tray::sync(false, false);
            return iced::Task::none();
        }
        Msg::HardwareChanged if s.core.live_mode => {
            #[cfg(windows)]
            {
                s.core.hardware = hardware::Hardware::discover();
                coreshift_core::logging::info(
                    "hardware",
                    format!(
                        "topologia de video atualizada | monitores={}",
                        s.core.hardware.monitors.len()
                    ),
                );
            }
            s.core.update_desktop(s.demo.profiles.get(s.demo.current));
            sync_watch_filter(s);
            return iced::Task::none();
        }
        Msg::Tick => {
            if let Some(note) = s.core.tick_live(&s.demo.profiles, s.demo.listening) {
                s.demo.note = note;
            }
            s.core.update_desktop(s.demo.profiles.get(s.demo.current));
            if let Some(desktop) = &s.core.live_desktop_label {
                s.demo.desktop[0] = desktop.clone();
            }
            sync_watch_filter(s);
            tray::sync(
                s.demo.listening,
                s.core.coordinator.active_session().is_some() || s.demo.session.is_some(),
            );
            return iced::Task::none();
        }
        Msg::TestDisplay => {
            if let Some(profile) = s.demo.profiles.get(s.demo.current) {
                s.demo.note = s.core.start_or_cancel_test(profile);
            }
            sync_watch_filter(s);
            return iced::Task::none();
        }
        Msg::PickExeFile => {
            if let Some(path) = coreshift_windows::tools::pick_executable_dialog()
                && let Some(form) = s.demo.form.as_mut()
            {
                if form.name.trim().is_empty() {
                    form.name = coreshift_core::profiles::extract_process_name(&path);
                }
                form.exe = path;
                form.error = "";
            }
            return iced::Task::none();
        }
        Msg::NetworkInfoLoaded(adapter, dns) => {
            s.core.adapter_name = adapter;
            s.demo.draft = if dns.contains("1.1.1.1") {
                model::DNS[1]
            } else if dns.contains("8.8.8.8") {
                model::DNS[2]
            } else if dns.contains("9.9.9.9") {
                model::DNS[3]
            } else {
                model::DNS[0]
            };
            s.core.current_dns = dns;
            return iced::Task::none();
        }
        Msg::DnsMeasured(samples) => {
            s.core.dns_measuring = false;
            s.core.dns_results = samples;
            if let Some((best, ms)) =
                coreshift_core::network::pick_fastest_server(&s.core.dns_results)
            {
                coreshift_core::logging::info(
                    "network",
                    format!("benchmark DNS concluido | mais_rapido={best} | mediana={ms}ms"),
                );
                s.demo.note = format!("Mais rápido: {best} ({ms} ms de mediana).");
            } else {
                coreshift_core::logging::warn(
                    "network",
                    "benchmark DNS concluido sem servidor com 5 respostas validas",
                );
                s.demo.note = "Medição DNS concluída.".into();
            }
            return iced::Task::none();
        }
        Msg::DnsApplied(res) => {
            match res {
                Ok(msg) => {
                    coreshift_core::logging::info("network", msg.clone());
                    s.demo.note = msg;
                    return iced::Task::perform(
                        run_blocking(coreshift_windows::tools::read_primary_network_info),
                        |(a, d)| Msg::NetworkInfoLoaded(a, d),
                    );
                }
                Err(err) => {
                    coreshift_core::logging::error("network", err.clone());
                    s.demo.note = err;
                }
            }
            return iced::Task::none();
        }
        Msg::RefreshWinget => {
            if s.core.winget_busy {
                return iced::Task::none();
            }
            s.core.winget_busy = true;
            s.core.winget_status = "Consultando WinGet...".into();
            return iced::Task::perform(
                run_blocking(coreshift_windows::tools::query_winget_upgrades),
                Msg::WingetLoaded,
            );
        }
        Msg::WingetLoaded(res) => {
            s.core.winget_busy = false;
            match res {
                Ok(coreshift_core::updates::WingetInventory::Empty) => {
                    coreshift_core::logging::info(
                        "updates",
                        "winget: nenhuma atualizacao disponivel",
                    );
                    s.core.winget_packages.clear();
                    s.core.winget_status = "Todos os programas estão atualizados.".into();
                }
                Ok(coreshift_core::updates::WingetInventory::Available(list)) => {
                    coreshift_core::logging::info(
                        "updates",
                        format!("winget: {} atualizacao(oes) disponivel(is)", list.len()),
                    );
                    s.core.winget_status = if list.len() == 1 {
                        "1 atualização disponível.".into()
                    } else {
                        format!("{} atualizações disponíveis.", list.len())
                    };
                    s.core.winget_packages = list;
                }
                Ok(coreshift_core::updates::WingetInventory::IncompatibleOutput(msg)) => {
                    coreshift_core::logging::warn(
                        "updates",
                        format!("winget saida incompativel: {msg}"),
                    );
                    s.core.winget_packages.clear();
                    s.core.winget_status = format!("Saída do WinGet incompatível: {msg}");
                }
                Err(err) => {
                    coreshift_core::logging::error("updates", err.clone());
                    s.core.winget_packages.clear();
                    s.core.winget_status = err;
                }
            }
            return iced::Task::none();
        }
        Msg::UpgradeWinget(id) => {
            if s.core.winget_busy {
                return iced::Task::none();
            }
            s.core.winget_busy = true;
            s.demo.note = format!("Atualizando {id} via WinGet...");
            return iced::Task::perform(
                run_blocking(move || coreshift_windows::tools::upgrade_winget_package(&id)),
                Msg::WingetUpgradeFinished,
            );
        }
        Msg::WingetUpgradeFinished(res) => {
            s.core.winget_busy = false;
            match res {
                Ok(msg) => {
                    s.demo.note = msg;
                    return iced::Task::perform(
                        run_blocking(coreshift_windows::tools::query_winget_upgrades),
                        Msg::WingetLoaded,
                    );
                }
                Err(err) => s.demo.note = err,
            }
            return iced::Task::none();
        }
        Msg::Option(idx, val) if s.core.live_mode => {
            match s.core.apply_system_tweak(idx, val) {
                Ok(()) => {
                    s.demo.system = s.core.read_system_states();
                    s.demo.note = "Ajuste aplicado no Windows.".into();
                }
                Err(err) => s.demo.note = err,
            }
            return iced::Task::none();
        }
        Msg::RestoreSystem if s.core.live_mode => {
            match s.core.restore_system_tweaks() {
                Ok(n) => {
                    s.demo.system = s.core.read_system_states();
                    s.demo.note = if n > 0 {
                        format!("{n} ajuste(s) restaurado(s) do backup.")
                    } else {
                        "Nenhum backup pendente para restaurar.".into()
                    };
                }
                Err(err) => s.demo.note = err,
            }
            return iced::Task::none();
        }
        Msg::Measure if s.core.live_mode => {
            if s.core.dns_measuring {
                return iced::Task::none();
            }
            s.core.dns_measuring = true;
            s.demo.note = "Medindo tempos de resposta DNS (UDP porta 53)...".into();
            return iced::Task::perform(
                run_blocking(|| {
                    coreshift_windows::tools::benchmark_dns_servers(&[
                        ("Cloudflare", "1.1.1.1"),
                        ("Google", "8.8.8.8"),
                        ("Quad9", "9.9.9.9"),
                    ])
                }),
                Msg::DnsMeasured,
            );
        }
        Msg::ApplyDns if s.core.live_mode => {
            let adapter = s.core.adapter_name.clone();
            let draft = s.demo.draft;
            s.demo.note = format!("Aplicando DNS ({draft}) em {adapter}...");
            return iced::Task::perform(
                run_blocking(move || {
                    let servers: Option<&[&str]> = match draft {
                        "Cloudflare" => Some(&["1.1.1.1", "1.0.0.1"]),
                        "Google" => Some(&["8.8.8.8", "8.8.4.4"]),
                        "Quad9" => Some(&["9.9.9.9", "149.112.112.112"]),
                        _ => None,
                    };
                    coreshift_windows::tools::apply_ipv4_dns(&adapter, servers)
                        .map(|()| format!("DNS aplicado ({draft})."))
                }),
                Msg::DnsApplied,
            );
        }
        Msg::RestoreDns if s.core.live_mode => {
            let adapter = s.core.adapter_name.clone();
            s.demo.note = format!("Restaurando DNS automático em {adapter}...");
            return iced::Task::perform(
                run_blocking(move || {
                    coreshift_windows::tools::apply_ipv4_dns(&adapter, None)
                        .map(|()| "DNS restaurado para Automático.".into())
                }),
                Msg::DnsApplied,
            );
        }
        Msg::ResolveConflict(restore) => {
            let choice = if restore {
                coreshift_core::recovery::ConflictResolution::RestoreSavedTarget
            } else {
                coreshift_core::recovery::ConflictResolution::KeepCurrent
            };
            s.demo.note = if s.core.resolve_conflict(choice) {
                if restore {
                    "Modo salvo restaurado e confirmado."
                } else {
                    "Modo atual preservado; pendência encerrada."
                }
            } else {
                "Não foi possível concluir a resolução do conflito."
            }
            .into();
            return iced::Task::none();
        }
        Msg::WindowOpened(id) => {
            return iced::Task::batch([
                window::raw_id::<Msg>(id).map(Msg::WindowStyled),
                window::is_maximized(id).map(Msg::WindowMaximized),
            ]);
        }
        Msg::WindowResized(id) => {
            return window::is_maximized(id).map(Msg::WindowMaximized);
        }
        Msg::WindowStyled(_hwnd) => {
            #[cfg(windows)]
            style_native_window(_hwnd);
            return iced::Task::none();
        }
        Msg::WindowDrag => {
            return window::oldest().and_then(window::drag);
        }
        Msg::WindowResize(dir) => {
            return window::oldest().and_then(move |id| window::drag_resize(id, dir));
        }
        Msg::WindowMinimize => {
            return window::oldest().and_then(|id| window::minimize(id, true));
        }
        Msg::WindowToggleMaximize => {
            return window::oldest().and_then(|id| {
                iced::Task::batch([
                    window::toggle_maximize(id),
                    window::is_maximized(id).map(Msg::WindowMaximized),
                ])
            });
        }
        Msg::WindowMaximized(max) => {
            s.demo.maximized = max;
            return iced::Task::none();
        }
        Msg::WindowSystemMenu => {
            return window::oldest().and_then(window::show_system_menu);
        }
        Msg::WindowCloseRequest => {
            return window::oldest().map(|id| match id {
                Some(id) => Msg::WindowClose(id),
                None => Msg::Tray(tray::Event::Quit),
            });
        }
        Msg::WindowClose(id) => {
            if s.demo.appearance.tray_on_close {
                s.demo.note = "CoreShift continua na bandeja do sistema.".into();
                return window::set_mode(id, window::Mode::Hidden);
            }
            s.core.shutdown_release();
            tray::shutdown();
            return iced::exit();
        }
        Msg::SetDvrService(disable) if s.core.live_mode => {
            #[cfg(windows)]
            {
                match coreshift_windows::registry::set_dvr_service_disabled(disable) {
                    Ok(status) => {
                        if !disable {
                            let _ = coreshift_windows::registry::restore_capture_settings();
                        }
                        s.core.dvr_status = status;
                        s.demo.system = s.core.read_system_states();
                        s.demo.note = if disable {
                            "Serviço DVR desativado no computador."
                        } else {
                            "Serviço DVR e ajustes de captura restaurados."
                        }
                        .into();
                        coreshift_core::logging::info(
                            "tweaks",
                            format!("servico DVR atualizado | desativado={disable} | status={status:?}"),
                        );
                    }
                    Err(err) => {
                        coreshift_core::logging::warn("tweaks", err.clone());
                        s.demo.note = err;
                    }
                }
            }
            return iced::Task::none();
        }
        Msg::SetWinGDisabled(disable) if s.core.live_mode => {
            #[cfg(windows)]
            {
                match coreshift_windows::registry::set_win_g_hotkey_disabled(disable) {
                    Ok(status) => {
                        s.core.dvr_status = status;
                        s.demo.note = if disable {
                            "Atalho Win+G bloqueado (vale ao reiniciar o Explorer ou a sessão)."
                        } else {
                            "Atalho Win+G reativado (vale ao reiniciar o Explorer ou a sessão)."
                        }
                        .into();
                        coreshift_core::logging::info(
                            "tweaks",
                            format!("atalho Win+G atualizado | bloqueado={disable}"),
                        );
                    }
                    Err(err) => {
                        coreshift_core::logging::warn("tweaks", err.clone());
                        s.demo.note = err;
                    }
                }
            }
            return iced::Task::none();
        }
        Msg::RemoveGameBar if s.core.live_mode => {
            #[cfg(windows)]
            {
                match coreshift_windows::registry::remove_game_bar_for_user() {
                    Ok(status) => {
                        s.core.dvr_status = status;
                        s.demo.system = s.core.read_system_states();
                        s.demo.note = "Game Bar removido desta conta (Win+G desativado).".into();
                        coreshift_core::logging::info(
                            "tweaks",
                            format!("Game Bar removido desta conta | status={status:?}"),
                        );
                    }
                    Err(err) => {
                        coreshift_core::logging::warn("tweaks", err.clone());
                        s.demo.note = err;
                    }
                }
            }
            return iced::Task::none();
        }
        Msg::OpenGameBarStore => {
            #[cfg(windows)]
            coreshift_windows::registry::open_game_bar_store();
            s.demo.note = "Microsoft Store aberta para reinstalar o Game Bar.".into();
            return iced::Task::none();
        }
        Msg::Autostart(on) if s.core.live_mode => {
            #[cfg(windows)]
            {
                let exe = std::env::current_exe()
                    .ok()
                    .and_then(|p| p.to_str().map(str::to_owned))
                    .unwrap_or_default();
                match coreshift_windows::registry::set_autostart_enabled(on, &exe) {
                    Ok(()) => {
                        s.demo.autostart = on;
                        s.demo.note = if on {
                            "Inicialização com o Windows ativada."
                        } else {
                            "Inicialização com o Windows desativada."
                        }
                        .into();
                        coreshift_core::logging::info(
                            "autostart",
                            format!("inicializacao com windows atualizada | ativo={on}"),
                        );
                    }
                    Err(err) => {
                        coreshift_core::logging::warn("autostart", err.clone());
                        s.demo.note = err;
                    }
                }
            }
            return iced::Task::none();
        }
        Msg::Tray(event) => match event {
            tray::Event::Show => {
                return window::oldest().and_then(|id| {
                    iced::Task::batch([
                        window::set_mode(id, window::Mode::Windowed),
                        window::gain_focus(id),
                    ])
                });
            }
            tray::Event::ToggleMonitor => {
                return dispatch(s, Msg::Monitor(!s.demo.listening));
            }
            tray::Event::TogglePlay => {
                if s.core.live_mode {
                    if let Some(p) = s.demo.profiles.get(s.demo.current) {
                        s.demo.note = s.core.start_or_cancel_test(p);
                    }
                } else if s.demo.session.is_some() {
                    s.demo.change(Msg::Finish);
                } else {
                    s.demo.change(Msg::Play);
                }
                sync_watch_filter(s);
                tray::sync(
                    s.demo.listening,
                    s.core.coordinator.active_session().is_some() || s.demo.session.is_some(),
                );
                return iced::Task::none();
            }
            tray::Event::Quit => {
                s.core.shutdown_release();
                tray::shutdown();
                return iced::exit();
            }
        },
        _ => {}
    }
    let task = match m {
        Msg::Tab(true) => operation::focus_previous(),
        Msg::Tab(false) => operation::focus_next(),
        Msg::Edit(_) => operation::focus("nome"),
        Msg::Choose if !s.demo.chooser => operation::focus("busca"),
        _ => iced::Task::none(),
    };
    let reset_scroll = matches!(
        m,
        Msg::Nav(_) | Msg::Pick(_) | Msg::Choose | Msg::Edit(_) | Msg::Reset | Msg::ConfirmRemove
    ) || (matches!(m, Msg::Cancel) && (s.demo.form.is_some() || s.demo.chooser));
    use model::Field;
    let m = match m {
        Msg::Set(f @ (Field::Monitor | Field::Energy), value) if s.core.live_mode => {
            Msg::Set(f, s.core.hardware.key(f, value))
        }
        msg => msg,
    };
    let persist_profiles = s.core.live_mode
        && matches!(
            m,
            Msg::Save
                | Msg::ConfirmRemove
                | Msg::Set(
                    Field::Monitor
                        | Field::Mode
                        | Field::Rate
                        | Field::Return
                        | Field::Scaling
                        | Field::Cpu
                        | Field::Gpu
                        | Field::Energy,
                    _
                )
                | Msg::Switch(_)
                | Msg::PersistAltTab(_)
                | Msg::Key(_)
        );
    let fresh = matches!(m, Msg::Save) && s.demo.form.as_ref().is_some_and(|f| f.new);
    let adjust = matches!(m, Msg::Set(Field::Mode | Field::Monitor, _));
    let refresh = matches!(
        m,
        Msg::Pick(_) | Msg::Save | Msg::ConfirmRemove | Msg::Set(Field::Monitor, _)
    );
    let save = matches!(m, Msg::Save);
    let previous = s.demo.appearance;
    s.demo.change(m);
    if s.core.live_mode && refresh {
        s.core.update_desktop(s.demo.profiles.get(s.demo.current));
    }
    if persist_profiles && (!save || s.demo.form.is_none()) {
        if (fresh || adjust)
            && let Some(p) = s.demo.profiles.get_mut(s.demo.current)
        {
            s.core.hardware.adjust(p, fresh);
        }
        if let Err(err) = crate::engine::save_profiles_to_disk(&s.demo.profiles) {
            s.demo.note = "Não foi possível salvar os perfis.".into();
            coreshift_core::logging::warn("profiles", err.to_string());
        } else {
            if let Some(p) = s.demo.profiles.get(s.demo.current) {
                coreshift_core::logging::info(
                    "profiles",
                    format!(
                        "perfis salvos | total={} | video={}({} {}) | persist_alt_tab={} | cpu={} | gpu={} | energia={} | win_key={}",
                        s.demo.profiles.len(),
                        p.resolution,
                        p.mode,
                        p.rate,
                        p.persist_alt_tab,
                        p.cpu,
                        p.gpu,
                        p.energy,
                        p.block
                    ),
                );
            }
            if save {
                s.demo.note = "Perfil salvo.".into();
            }
        }
    }
    sync_watch_filter(s);
    tray::sync(
        s.demo.listening,
        s.core.coordinator.active_session().is_some() || s.demo.session.is_some(),
    );
    if previous != s.demo.appearance {
        s.save_appearance();
    }
    if save && let Some(form) = &s.demo.form {
        return operation::focus(if form.name_invalid() { "nome" } else { "exe" });
    }
    if reset_scroll || (save && s.demo.form.is_none()) {
        iced::Task::batch([
            operation::snap_to("conteudo", iced::widget::scrollable::RelativeOffset::START),
            task,
        ])
    } else {
        task
    }
}
fn main() -> iced::Result {
    #[cfg(feature = "preview")]
    if std::env::args().any(|v| v == "--capture") {
        return preview::run();
    }
    let minimized = std::env::args().any(|v| v == "--minimized");
    coreshift_core::logging::init_global(crate::engine::log_path());
    std::panic::set_hook(Box::new(|info| {
        coreshift_core::logging::error("panic", format!("panico nao tratado: {info}"));
    }));
    let initial_size = {
        #[cfg(windows)]
        {
            use coreshift_core::{profiles::MonitorId, sessions::DisplayAdapter};
            match coreshift_windows::display::WinDisplayAdapter
                .read_display(&MonitorId::new("PRIMARY"))
            {
                Ok(snap) if snap.active_mode.width >= 2200 => Size::new(1320., 880.),
                _ => Size::new(1080., 740.),
            }
        }
        #[cfg(not(windows))]
        {
            Size::new(1140., 820.)
        }
    };
    iced::application(
        move || {
            let app = Interface::open_live(appearance::path());
            sync_watch_filter(&app);
            tray::sync(
                app.demo.listening,
                app.core.coordinator.active_session().is_some() || app.demo.session.is_some(),
            );
            if minimized {
                coreshift_core::logging::info("startup", "iniciado minimizado na bandeja (--minimized)");
            }
            let task = iced::Task::perform(
                run_blocking(coreshift_windows::tools::read_primary_network_info),
                |(a, d)| Msg::NetworkInfoLoaded(a, d),
            );
            (app, task)
        },
        dispatch,
        Interface::view,
    )
    .executor::<UiExecutor>()
    .title("CoreShift")
    .theme(Interface::theme)
    .font(ui::FONTS[0])
    .font(ui::FONTS[1])
    .font(ui::FONTS[2])
    .font(ui::FONTS[3])
    .default_font(ui::FONT)
    .subscription(events)
    .window(window::Settings {
        size: initial_size,
        min_size: Some(Size::new(370., 510.)),
        position: window::Position::Centered,
        visible: !minimized,
        decorations: false,
        exit_on_close_request: false,
        icon: window::icon::from_rgba(
            include_bytes!("../assets/window-icon-32.rgba").to_vec(),
            32,
            32,
        )
        .ok(),
        ..Default::default()
    })
    .run()
}
