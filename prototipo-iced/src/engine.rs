//! Motor real do CoreShift conectando a GUI Iced aos adaptadores nativos Windows.
#[cfg(test)]
#[path = "portability_tests.rs"]
mod portability_tests;
use crate::hardware::{Hardware, intern_label, mode_text};
use crate::model::{ENERGY, PRIORITIES, Profile, RETURNS, SCALING_DEFAULT, SCALINGS};
use coreshift_core::{
    display_test::{ManualDisplayTest, TestOutcome},
    legacy::{CoexistenceGuard, CoexistenceState},
    logging,
    network::BenchmarkSample,
    profiles::{
        DisplayMode, GameProfile, MonitorId, ProfileCatalog, ReturnPolicy, ScalingMode,
        VideoSettings,
    },
    recovery::{ConflictResolution, FileJournalStore, JournalStore},
    resources::{PriorityLevel, ResourceEvent, ResourcePolicy, SessionResourcesCoordinator},
    sessions::{Clock, CoordinatorEvent, DisplayAdapter, PreparedReleaseReason, SessionCoordinator},
    tweaks::{ObservedState, TweaksCoordinator, find_spec},
    updates::{ShutdownCoordinator, WingetPackage},
};
use std::{
    collections::HashSet,
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

#[cfg(windows)]
use coreshift_windows::{
    coexistence::WinCoexistenceGuard,
    display::WinDisplayAdapter,
    keyboard::WinKeyBlocker,
    power::WinPowerPlanAdapter,
    priorities::WinPriorityAdapter,
    process::{WinProcessProbe, read_self_health},
    registry::{DvrStatus, WinSystemStore, read_dvr_status, windows_build_number},
};

pub const SYSTEM_IDS: [&str; 18] = [
    // Jogos (3)
    "GameMode",
    "WindowedOptimizations",
    "BackgroundRecording",
    // Interface (3)
    "VisualEffects",
    "Transparency",
    "ClientAreaAnimations",
    // Sugestões (8)
    "PersonalizedOffers",
    "AdvertisingId",
    "SuggestedContent",
    "SuggestedNotifications",
    "LockScreenTips",
    "WindowsTips",
    "WelcomeExperience",
    "DeviceSetup",
    // Privacidade (4)
    "LaunchTracking",
    "ImproveTyping",
    "PersonalizeTyping",
    "OnlineSpeech",
];

struct RealClock {
    origin: Instant,
}

impl Default for RealClock {
    fn default() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl Clock for RealClock {
    fn now_ms(&self) -> u64 {
        self.origin.elapsed().as_millis() as u64
    }
}

pub fn data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let dir = env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let dir = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    dir.filter(|d| d.is_absolute()).map(|d| d.join("CoreShift"))
}

fn journal_path() -> PathBuf {
    data_dir()
        .unwrap_or_else(env::temp_dir)
        .join("recovery.journal")
}

pub fn profiles_path() -> Option<PathBuf> {
    data_dir().map(|d| d.join("profiles.ini"))
}

pub fn log_path() -> Option<PathBuf> {
    data_dir().map(|d| d.join("logs").join("coreshift.log"))
}

pub fn open_logs_folder() {
    if let Some(dir) = log_path().and_then(|p| p.parent().map(PathBuf::from)) {
        let _ = fs::create_dir_all(&dir);
        #[cfg(windows)]
        {
            let _ = std::process::Command::new("explorer").arg(&dir).spawn();
        }
    }
}

fn parse_mode_strings(mode: &str, rate: &str) -> Option<DisplayMode> {
    let mut nums = mode
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty());
    let width = nums.next()?.parse().ok()?;
    let height = nums.next()?.parse().ok()?;
    let hz = rate
        .split(|c: char| !c.is_ascii_digit())
        .find(|s| !s.is_empty())
        .and_then(|s| s.parse().ok())?;
    let mode = DisplayMode::new(width, height, hz);
    mode.validate().ok()?;
    Some(mode)
}

fn parse_return_policy(back: &str) -> ReturnPolicy {
    if back == RETURNS[0] {
        return ReturnPolicy::Automatic;
    }
    let mut nums = back
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty());
    let w = nums.next().and_then(|s| s.parse().ok());
    let h = nums.next().and_then(|s| s.parse().ok());
    let hz = nums.next().and_then(|s| s.parse().ok());
    match (w, h, hz) {
        (Some(w), Some(h), Some(hz)) => ReturnPolicy::Explicit(DisplayMode::new(w, h, hz)),
        _ => ReturnPolicy::Automatic,
    }
}

fn parse_priority(label: &str) -> Option<PriorityLevel> {
    match label {
        "Baixa" => Some(PriorityLevel::BelowNormal),
        "Normal" => Some(PriorityLevel::Normal),
        "Acima do normal" => Some(PriorityLevel::AboveNormal),
        "Alta" => Some(PriorityLevel::High),
        _ => None,
    }
}

fn parse_power_plan(label: &str) -> Option<String> {
    match label {
        "Equilibrado" => Some("381b4222-f694-41f0-9685-ff5bb260df2e".into()),
        "Alto desempenho" => Some("8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c".into()),
        _ => None,
    }
}

fn parse_scaling(label: &str) -> ScalingMode {
    if label == SCALINGS[1] {
        ScalingMode::Stretched
    } else if label == SCALINGS[2] {
        ScalingMode::Centered
    } else {
        ScalingMode::DriverDefault
    }
}

pub fn save_profiles_to_disk(profiles: &[Profile]) -> std::io::Result<()> {
    let path =
        profiles_path().ok_or_else(|| std::io::Error::other("diretório de perfis indisponível"))?;
    write_profiles(&path, profiles)
}
fn write_profiles(path: &Path, profiles: &[Profile]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut out = String::from("version=2\n");
    for p in profiles {
        out.push_str(&format!(
            "profile={}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}\n",
            p.name.replace('|', " "),
            p.exe.replace('|', " "),
            p.screen,
            p.mode,
            p.rate,
            p.back,
            p.cpu,
            p.gpu,
            p.energy,
            p.resolution,
            p.block,
            p.scaling,
            p.persist_alt_tab
        ));
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = fs::File::create(&tmp)?;
    file.write_all(out.as_bytes())?;
    file.sync_data()?;
    drop(file);
    fs::rename(&tmp, path)
}

pub fn load_profiles_from_disk(path: &Path) -> Option<Vec<Profile>> {
    let raw = fs::read_to_string(path).ok()?;
    let mut list = Vec::new();
    for line in raw.lines() {
        let Some(rest) = line.strip_prefix("profile=") else {
            continue;
        };
        let cols: Vec<&str> = rest.split('|').collect();
        if cols.len() < 11 {
            continue;
        }
        let pick = |slice: &'static [&'static str], val: &str| -> &'static str {
            slice
                .iter()
                .copied()
                .find(|&x| x == val)
                .unwrap_or(slice[0])
        };
        list.push(Profile {
            name: cols[0].to_string(),
            exe: cols[1].to_string(),
            screen: intern_label(cols[2]),
            mode: intern_label(cols[3]),
            rate: intern_label(cols[4]),
            scaling: cols
                .get(11)
                .map(|v| pick(SCALINGS, v))
                .unwrap_or(SCALING_DEFAULT),
            back: intern_label(cols[5]),
            cpu: pick(PRIORITIES, cols[6]),
            gpu: pick(PRIORITIES, cols[7]),
            energy: parse_power_plan(cols[8])
                .map(|id| intern_label(&id))
                .unwrap_or_else(|| intern_label(cols[8])),
            resolution: cols[9].parse().unwrap_or(false),
            persist_alt_tab: cols
                .get(12)
                .and_then(|v| v.parse().ok())
                .unwrap_or(false),
            block: cols[10].parse().unwrap_or(false),
        });
    }
    Some(list)
}

pub struct LiveEngine {
    pub hardware: Hardware,
    pub live_mode: bool,
    pub coordinator: SessionCoordinator<FileJournalStore>,
    pub resources: SessionResourcesCoordinator,
    pub tweaks: TweaksCoordinator,
    pub shutdown: ShutdownCoordinator,
    pub display_test: Option<ManualDisplayTest>,
    pub test_remaining_secs: u64,
    pub live_desktop_label: Option<String>,
    pub legacy_warning: Option<&'static str>,
    pub windows_build: u32,
    pub adapter_name: String,
    pub current_dns: String,
    pub dns_measuring: bool,
    pub dns_results: Vec<BenchmarkSample>,
    pub winget_busy: bool,
    pub winget_status: String,
    pub winget_packages: Vec<WingetPackage>,
    session_started_at: Option<Instant>,
    session_reapply_count: u32,
    #[cfg(windows)]
    pub dvr_status: DvrStatus,
    clock: RealClock,
    #[cfg(windows)]
    key_blocker: WinKeyBlocker,
}

impl Default for LiveEngine {
    fn default() -> Self {
        let dummy_path = env::temp_dir().join(format!(
            "coreshift-test-{}-{}.journal",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        Self {
            live_mode: false,
            hardware: Hardware::default(),
            coordinator: SessionCoordinator::new(FileJournalStore::new(dummy_path)),
            resources: SessionResourcesCoordinator::new(),
            tweaks: TweaksCoordinator::new(),
            shutdown: ShutdownCoordinator::new(),
            display_test: None,
            test_remaining_secs: 0,
            live_desktop_label: None,
            legacy_warning: None,
            windows_build: 22621,
            adapter_name: "Ethernet".into(),
            current_dns: "Automático".into(),
            dns_measuring: false,
            dns_results: Vec::new(),
            winget_busy: false,
            winget_status: "Clique em Buscar atualizações para consultar o WinGet.".into(),
            winget_packages: Vec::new(),
            session_started_at: None,
            session_reapply_count: 0,
            #[cfg(windows)]
            dvr_status: DvrStatus::default(),
            clock: RealClock::default(),
            #[cfg(windows)]
            key_blocker: WinKeyBlocker::default(),
        }
    }
}

impl LiveEngine {
    pub fn open_live(profiles: &[Profile]) -> Self {
        let mut engine = Self {
            live_mode: true,
            coordinator: SessionCoordinator::new(FileJournalStore::new(journal_path())),
            ..Self::default()
        };

        #[cfg(windows)]
        {
            engine.windows_build = windows_build_number();
            engine.hardware = Hardware::discover();
            engine.dvr_status = read_dvr_status();
            let active_str = match WinDisplayAdapter.read_display(&MonitorId::new("PRIMARY")) {
                Ok(snap) => {
                    let text = format!(
                        "{} × {} · {} Hz",
                        snap.active_mode.width, snap.active_mode.height, snap.active_mode.hz
                    );
                    engine.live_desktop_label = Some(text.clone());
                    text
                }
                Err(err) => {
                    logging::warn(
                        "display",
                        format!("leitura inicial do monitor falhou: {err:?}"),
                    );
                    "indisponível".into()
                }
            };
            let persistent_str =
                match WinDisplayAdapter.read_persistent_mode(&MonitorId::new("PRIMARY")) {
                    Ok(m) => m.to_string(),
                    Err(_) => "indisponível".into(),
                };
            let health = read_self_health();
            let mon_summary = engine
                .hardware
                .monitors
                .iter()
                .map(|m| {
                    if m.friendly_name.is_empty() {
                        m.id.as_str().to_string()
                    } else {
                        format!("{} ({})", m.id, m.friendly_name)
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            logging::info(
                "startup",
                format!(
                    "CoreShift iniciado | versao={} | build={} | perfis={} | monitores=[{}] | ativo={} | persistente_logon={} | saude={}",
                    env!("CARGO_PKG_VERSION"),
                    engine.windows_build,
                    profiles.len(),
                    mon_summary,
                    active_str,
                    persistent_str,
                    health
                ),
            );
            match WinCoexistenceGuard.check() {
                CoexistenceState::LegacyJournalPending => {
                    logging::warn(
                        "startup",
                        "coexistencia: recovery.json.migration-pending do Utility Gamer detectado; escritas suspensas",
                    );
                    engine.legacy_warning =
                        Some("Diário do Utility Gamer pendente; escritas automáticas suspensas.");
                }
                CoexistenceState::LegacyRunning => {
                    logging::warn(
                        "startup",
                        "coexistencia: UtilityGamer.exe em execucao; controle simultaneo bloqueado",
                    );
                    engine.legacy_warning =
                        Some("Utility Gamer em execução; controle simultâneo bloqueado.");
                }
                CoexistenceState::Clear => {
                    let catalog = engine.build_catalog(profiles);
                    let mut display = WinDisplayAdapter;
                    engine
                        .coordinator
                        .reconcile_startup(&catalog, &WinProcessProbe, &mut display);
                    engine.log_coordinator_events();
                }
            }
        }
        engine
    }

    fn log_coordinator_events(&mut self) -> Option<String> {
        let mut feedback = None;
        for ev in self.coordinator.drain_events() {
            match ev {
                CoordinatorEvent::DesktopPrepared {
                    monitor,
                    prepared_mode,
                    return_target,
                    ..
                } => logging::info(
                    "session",
                    format!(
                        "desktop preparado pre-abertura | monitor={monitor} | preparado={prepared_mode} | retorno={return_target}"
                    ),
                ),
                CoordinatorEvent::PreparedDesktopReleased {
                    restored_mode,
                    reason,
                    ..
                } => {
                    logging::info(
                        "session",
                        format!(
                            "preparo pre-abertura encerrado | restaurado={restored_mode:?} | motivo={reason:?}"
                        ),
                    );
                    if reason == PreparedReleaseReason::Expired {
                        feedback =
                            Some("Prazo de preparo encerrado; desktop restaurado.".into());
                    }
                }
                CoordinatorEvent::SessionStarted {
                    applied_mode,
                    return_target,
                    ..
                } => logging::info(
                    "session",
                    format!(
                        "sessao iniciada | aplicado={applied_mode:?} | retorno={return_target:?}"
                    ),
                ),
                CoordinatorEvent::SessionResumedAfterCrash { .. } => logging::info(
                    "recovery",
                    "sessao retomada apos queda sem escrita",
                ),
                CoordinatorEvent::FastRestartTransition {
                    new_mode,
                    preserved_return,
                    ..
                } => logging::info(
                    "session",
                    format!(
                        "reinicio rapido | modo={new_mode:?} | retorno_preservado={preserved_return:?}"
                    ),
                ),
                CoordinatorEvent::SessionEnded {
                    restored_mode,
                    ..
                } => logging::info(
                    "session",
                    format!(
                        "sessao encerrada | restaurado={restored_mode:?}"
                    ),
                ),
                CoordinatorEvent::SessionModeReapplied {
                    observed_mode,
                    reapplied_mode,
                    ..
                } => {
                    self.session_reapply_count = self.session_reapply_count.saturating_add(1);
                    logging::warn(
                        "display",
                        format!(
                            "divergencia externa durante sessao; modo reaplicado | observado={observed_mode} | reaplicado={reapplied_mode} | total_reaplicacoes={}",
                            self.session_reapply_count
                        ),
                    );
                }
                CoordinatorEvent::SessionReapplyBudgetExhausted {
                    observed_mode,
                    ..
                } => {
                    logging::warn(
                        "display",
                        format!(
                            "limite de reaplicacao (3/min) atingido | observado={observed_mode}"
                        ),
                    );
                    feedback = Some(format!(
                        "O jogo tentou usar {} × {}; alinhe a resolução no perfil e no jogo.",
                        observed_mode.width, observed_mode.height
                    ));
                }
                CoordinatorEvent::RecoveryRestored { monitor, mode } => logging::info(
                    "recovery",
                    format!("recuperacao confirmada | monitor={monitor} | modo={mode}"),
                ),
                CoordinatorEvent::RecoveryClearedWithoutWrite { monitor, reason } => logging::info(
                    "recovery",
                    format!(
                        "pendencia encerrada sem escrita | monitor={monitor} | motivo={reason}"
                    ),
                ),
                CoordinatorEvent::RecoveryConflict {
                    monitor,
                    observed_mode,
                    return_target,
                } => logging::warn(
                    "recovery",
                    format!(
                        "conflito de recuperacao | monitor={monitor} | observado={observed_mode} | alvo_salvo={return_target}"
                    ),
                ),
                CoordinatorEvent::JournalWriteFailed(err) => {
                    logging::error("recovery", format!("falha ao gravar diario: {err}"));
                }
                CoordinatorEvent::JournalBlocked(err) => {
                    logging::error("recovery", format!("diario bloqueado por corrupcao: {err}"));
                }
                CoordinatorEvent::DisplayOperationFailed(err) => {
                    logging::error("display", format!("operacao de video falhou: {err:?}"));
                }
            }
        }
        feedback
    }

    pub fn profile_id_for(p: &Profile) -> String {
        let norm = coreshift_core::profiles::normalize_exe_path(&p.exe);
        if norm.is_empty() {
            format!("name:{}", p.name.to_lowercase())
        } else {
            format!("exe:{norm}")
        }
    }

    pub fn build_catalog(&self, profiles: &[Profile]) -> ProfileCatalog {
        let mut catalog = ProfileCatalog::new();
        for p in profiles {
            let id = Self::profile_id_for(p);
            let Some(target_mode) = parse_mode_strings(p.mode, p.rate) else {
                continue;
            };
            let monitor = match self.hardware.monitor_id(p.screen) {
                Some(id) => id,
                None if !p.resolution => MonitorId::new("PRIMARY"),
                // Desconectar o monitor não é o mesmo que fechar o jogo.
                None => {
                    let existing_mon = self
                        .coordinator
                        .active_session()
                        .filter(|s| s.profile.id == id)
                        .map(|s| s.monitor.clone())
                        .or_else(|| {
                            self.coordinator
                                .prepared_desktop()
                                .filter(|prep| prep.profile.id == id)
                                .map(|prep| prep.monitor.clone())
                        });
                    let Some(mon) = existing_mon else {
                        continue;
                    };
                    mon
                }
            };
            let video = VideoSettings {
                enabled: p.resolution,
                monitor,
                target_mode,
                scaling: parse_scaling(p.scaling),
                persist_during_session: p.persist_alt_tab,
                return_policy: parse_return_policy(p.back),
            };
            if let Ok(gp) = GameProfile::new(id, &p.name, &p.exe, video) {
                let _ = catalog.add(gp);
            }
        }
        // Se o perfil ativo foi excluído durante uma partida, mantém o executável no catálogo de
        // observação até o jogo encerrar para que vídeo e recursos sejam devolvidos no fechamento real.
        if let Some(active) = self.coordinator.active_session()
            && catalog.get(&active.profile.id).is_none()
            && let Ok(gp) = GameProfile::new(
                active.profile.id.clone(),
                &active.profile.name,
                &active.profile.normalized_exe_path,
                active.profile.video.clone(),
            )
        {
            let _ = catalog.add(gp);
        }
        catalog
    }

    /// Lê os estados reais dos 18 ajustes HKCU/SPI exibidos na aba Sistema (somente-leitura).
    pub fn read_system_states(&self) -> [Option<bool>; 18] {
        #[cfg(windows)]
        {
            let mut out = [None; 18];
            let store = WinSystemStore;
            for (i, id) in SYSTEM_IDS.iter().enumerate() {
                if let Some(spec) = find_spec(id) {
                    out[i] = match self.tweaks.read_state(spec, self.windows_build, &store) {
                        ObservedState::On => Some(true),
                        ObservedState::Off => Some(false),
                        ObservedState::Unknown | ObservedState::ReadError(_) => None,
                    };
                }
            }
            out
        }
        #[cfg(not(windows))]
        {
            [None; 18]
        }
    }

    pub fn apply_system_tweak(&mut self, index: usize, enable: bool) -> Result<(), String> {
        let Some(&id) = SYSTEM_IDS.get(index) else {
            return Err("Ajuste inválido.".into());
        };
        let Some(spec) = find_spec(id) else {
            return Err("Ajuste não encontrado no catálogo.".into());
        };
        #[cfg(windows)]
        {
            let mut store = WinSystemStore;
            let res = self
                .tweaks
                .apply(spec, enable, self.windows_build, true, &mut store)
                .map_err(|e| format!("Não foi possível aplicar {id}: {e:?}"));
            match &res {
                Ok(()) => logging::info(
                    "tweaks",
                    format!("ajuste aplicado | id={id} | enable={enable}"),
                ),
                Err(err) => logging::error("tweaks", err.clone()),
            }
            res
        }
        #[cfg(not(windows))]
        {
            let _ = (spec, enable);
            Err("Disponível apenas no Windows.".into())
        }
    }

    pub fn restore_system_tweaks(&mut self) -> Result<usize, String> {
        #[cfg(windows)]
        {
            let mut store = WinSystemStore;
            let mut restored = 0usize;
            for id in SYSTEM_IDS {
                if self.tweaks.has_backup(id)
                    && let Some(spec) = find_spec(id)
                {
                    self.tweaks
                        .restore(spec, &mut store)
                        .map_err(|e| format!("Falha ao restaurar {id}: {e:?}"))?;
                    restored += 1;
                }
            }
            Ok(restored)
        }
        #[cfg(not(windows))]
        {
            Ok(0)
        }
    }

    /// Ciclo real de 1 segundo: observa processos Windows, gerencia vídeo/energia/teclado/prioridades e teste 10 s.
    pub fn tick_live(&mut self, profiles: &[Profile], listening: bool) -> Option<String> {
        if !self.live_mode || self.legacy_warning.is_some() {
            return None;
        }
        #[cfg(windows)]
        {
            let mut display = WinDisplayAdapter;
            let mut note = None;

            // 2. Avança o teste manual de 10 s, se ativo.
            if let Some(mut test) = self.display_test.take() {
                match test.tick(&mut display, &self.clock) {
                    TestOutcome::Running { remaining_ms } => {
                        self.test_remaining_secs = remaining_ms.div_ceil(1000);
                        self.display_test = Some(test);
                    }
                    TestOutcome::Restored(mode) => {
                        self.test_remaining_secs = 0;
                        note = Some(format!("Teste encerrado; desktop restaurado ({mode})."));
                    }
                    TestOutcome::PreemptedByGame => {
                        self.test_remaining_secs = 0;
                    }
                    TestOutcome::RestoreFailed(err) => {
                        self.test_remaining_secs = 0;
                        note = Some(format!("Falha ao restaurar após teste: {err:?}"));
                    }
                }
            }

            // 3. Executa o coordenador real de sessões protegendo idle_snapshots durante teste 10 s.
            let was_active_id = self
                .coordinator
                .active_session()
                .map(|s| s.profile.id.clone());
            self.coordinator.set_manual_test_origin(
                self.display_test
                    .as_ref()
                    .map(|t| (t.monitor().clone(), t.original_mode())),
            );
            self.coordinator.set_monitoring(listening);
            let catalog = self.build_catalog(profiles);
            self.coordinator
                .poll(&catalog, &WinProcessProbe, &mut display, &self.clock);
            if let Some(ev_note) = self.log_coordinator_events() {
                note = Some(ev_note);
            }

            // Se um jogo iniciou durante um teste de 10 s no mesmo monitor, cede controle limpo.
            if let Some(active) = self.coordinator.active_session()
                && let Some(test) = self.display_test.as_mut()
                && test.preempt_if_same_monitor(&active.monitor)
            {
                self.display_test = None;
                self.test_remaining_secs = 0;
                self.coordinator.set_manual_test_origin(None);
            }

            // 4. Sincroniza recursos complementares (energia, tecla Windows, CPU/GPU).
            let mut power = WinPowerPlanAdapter;
            let mut prio = WinPriorityAdapter;
            match (was_active_id, self.coordinator.active_session()) {
                (None, Some(active)) => {
                    self.session_started_at = Some(Instant::now());
                    self.session_reapply_count = 0;
                    let persist_now = WinDisplayAdapter
                        .read_persistent_mode(&active.monitor)
                        .map(|m| m.to_string())
                        .unwrap_or_else(|_| "indisponivel".into());
                    logging::info(
                        "telemetry",
                        format!(
                            "entrada em partida | monitor={} | escala={:?} | persist_alt_tab={} | persistente_atual={} | saude={}",
                            active.monitor,
                            active.profile.video.scaling,
                            active.profile.video.persist_during_session,
                            persist_now,
                            read_self_health()
                        ),
                    );
                    note = Some(format!("Perfil {} aplicado.", active.profile.name));
                    if let Some(ui_prof) = profiles
                        .iter()
                        .find(|p| Self::profile_id_for(p) == active.profile.id)
                    {
                        let target = self.hardware.power_target(ui_prof.energy);
                        if target.is_none() && ui_prof.energy != ENERGY[0] {
                            logging::warn(
                                "resources",
                                format!("plano indisponível | alvo={}", ui_prof.energy),
                            );
                            note = Some("Plano indisponível. Energia mantida.".into());
                        }
                        self.resources.enter_profile(
                            ResourcePolicy {
                                profile_id: active.profile.id.clone(),
                                power_plan_guid: target,
                                block_windows_key: ui_prof.block,
                                cpu_priority: parse_priority(ui_prof.cpu),
                                gpu_priority: parse_priority(ui_prof.gpu),
                            },
                            &mut power,
                            &mut self.key_blocker,
                        );
                        self.resources.sync_priorities(
                            &active.profile.id,
                            &active.instances,
                            &mut prio,
                        );
                        logging::info(
                            "resources",
                            format!(
                                "recursos da partida | cpu={} | gpu={} | energia={} | win_key={}",
                                ui_prof.cpu,
                                ui_prof.gpu,
                                ui_prof.energy,
                                ui_prof.block
                            ),
                        );
                    }
                }
                (Some(_), Some(active)) => {
                    self.resources.sync_priorities(
                        &active.profile.id,
                        &active.instances,
                        &mut prio,
                    );
                }
                (Some(old_id), None) => {
                    self.resources
                        .leave_profile(&old_id, &mut power, &mut self.key_blocker);
                    self.resources
                        .restore_priorities_for_live(&HashSet::new(), &mut prio);
                    logging::info("resources", "recursos restaurados");
                    let dur_s = self
                        .session_started_at
                        .take()
                        .map(|t| t.elapsed().as_secs())
                        .unwrap_or(0);
                    let persist_after = WinDisplayAdapter
                        .read_persistent_mode(&MonitorId::new("PRIMARY"))
                        .map(|m| m.to_string())
                        .unwrap_or_else(|_| "indisponivel".into());
                    logging::info(
                        "telemetry",
                        format!(
                            "resumo da partida | duracao_s={dur_s} | reaplicacoes={} | persistente_final={persist_after} | saude={}",
                            self.session_reapply_count,
                            read_self_health()
                        ),
                    );
                    self.session_reapply_count = 0;
                    note = Some("Partida encerrada; desktop restaurado.".into());
                }
                (None, None) => {}
            }

            // Registra eventos de recursos (energia, tecla Windows, CPU/GPU).
            for ev in self.resources.drain_events() {
                match ev {
                    ResourceEvent::PowerPlanUnavailable { guid, reason } => {
                        logging::warn(
                            "resources",
                            format!("plano indisponível | guid={guid} | motivo={reason}"),
                        );
                        note = Some("Plano de energia indisponível. A sessão continua.".into());
                    }
                    ResourceEvent::PowerPlanApplied { guid, original } => logging::info(
                        "resources",
                        format!("plano de energia aplicado | alvo={guid} | original={original}"),
                    ),
                    ResourceEvent::PowerPlanRestored { guid } => logging::info(
                        "resources",
                        format!("plano de energia restaurado | guid={guid}"),
                    ),
                    ResourceEvent::WindowsKeyBlocked => {
                        logging::info("resources", "tecla Windows bloqueada");
                    }
                    ResourceEvent::WindowsKeyReleased => {
                        logging::info("resources", "tecla Windows liberada");
                    }
                    ResourceEvent::WindowsKeyReleasePending(msg) => {
                        logging::error(
                            "resources",
                            format!("falha ao liberar tecla Windows: {msg}"),
                        );
                    }
                    ResourceEvent::PriorityConfirmed {
                        instance,
                        kind,
                        level,
                    } => logging::info(
                        "resources",
                        format!(
                            "prioridade confirmada | pid={} | tipo={kind:?} | nivel={level:?}",
                            instance.pid
                        ),
                    ),
                    ResourceEvent::PriorityPreservedRealtime { instance, kind } => logging::warn(
                        "resources",
                        format!(
                            "prioridade Realtime preservada | pid={} | tipo={kind:?}",
                            instance.pid
                        ),
                    ),
                    ResourceEvent::PriorityExternalDivergence {
                        instance,
                        kind,
                        applied,
                        observed,
                    } => {
                        logging::warn(
                            "resources",
                            format!(
                                "divergencia externa de prioridade (sem reaplicar) | pid={} | tipo={kind:?} | aplicado={applied:?} | observado={observed:?}",
                                instance.pid
                            ),
                        );
                        note = Some(format!(
                            "Aviso: prioridade de {kind:?} alterada externamente para {observed:?}."
                        ));
                    }
                }
            }

            note
        }
        #[cfg(not(windows))]
        {
            let _ = (profiles, listening);
            None
        }
    }

    pub fn update_desktop(&mut self, selected: Option<&Profile>) {
        #[cfg(windows)]
        {
            let id = self
                .coordinator
                .active_session()
                .map(|s| s.monitor.clone())
                .or_else(|| self.coordinator.prepared_desktop().map(|p| p.monitor.clone()))
                .or_else(|| match selected {
                    Some(p) => self.hardware.monitor_id(p.screen),
                    None => self.hardware.monitors.first().map(|m| m.id.clone()),
                });
            self.live_desktop_label = Some(
                id.and_then(|id| WinDisplayAdapter.read_active_mode_fast(&id).ok())
                    .map(mode_text)
                    .unwrap_or_else(|| "Indisponível".into()),
            );
        }
    }

    pub fn start_or_cancel_test(&mut self, profile: &Profile) -> String {
        #[cfg(windows)]
        {
            let mut display = WinDisplayAdapter;
            if let Some(mut test) = self.display_test.take() {
                self.test_remaining_secs = 0;
                self.coordinator.set_manual_test_origin(None);
                return match test.cancel(&mut display) {
                    TestOutcome::Restored(m) => {
                        format!("Teste cancelado; desktop restaurado ({m}).")
                    }
                    TestOutcome::RestoreFailed(e) => format!("Falha ao restaurar: {e:?}"),
                    _ => "Teste encerrado.".into(),
                };
            }
            let Some(monitor) = self.hardware.monitor_id(profile.screen) else {
                return "Monitor desconectado. Escolha outro monitor.".into();
            };
            let Some(target) = parse_mode_strings(profile.mode, profile.rate) else {
                return "Escolha uma resolução e uma frequência válidas.".into();
            };
            let blocked = self.legacy_warning.is_some()
                || self.coordinator.has_pending_work()
                || self.coordinator.is_journal_blocked()
                || self.coordinator.active_session().is_some()
                || self.coordinator.pending_conflict().is_some();
            match ManualDisplayTest::start_with_scaling(
                monitor,
                target,
                parse_scaling(profile.scaling),
                blocked,
                &mut display,
                &self.clock,
            ) {
                Ok(test) => {
                    self.test_remaining_secs = 10;
                    self.coordinator
                        .set_manual_test_origin(Some((test.monitor().clone(), test.original_mode())));
                    self.display_test = Some(test);
                    format!("Testando {target} por 10 segundos...")
                }
                Err(err) => format!("Não foi possível iniciar o teste: {err:?}"),
            }
        }
        #[cfg(not(windows))]
        {
            let _ = profile;
            "Teste de vídeo disponível apenas no Windows.".into()
        }
    }

    pub fn resolve_conflict(&mut self, choice: ConflictResolution) -> bool {
        #[cfg(windows)]
        {
            let mut display = WinDisplayAdapter;
            self.coordinator
                .resolve_conflict(choice, &mut display)
                .is_ok()
        }
        #[cfg(not(windows))]
        {
            let _ = choice;
            false
        }
    }

    pub fn pause_monitoring(&mut self) {
        #[cfg(windows)]
        {
            let mut display = WinDisplayAdapter;
            let mut power = WinPowerPlanAdapter;
            let mut prio = WinPriorityAdapter;
            let active_id = self
                .coordinator
                .active_session()
                .map(|s| s.profile.id.clone());
            let live_instances: HashSet<_> = self
                .coordinator
                .active_session()
                .map(|s| s.instances.iter().cloned().collect())
                .unwrap_or_default();
            self.coordinator.pause_and_release(&mut display);
            let _ = self.log_coordinator_events();
            if let Some(id) = active_id {
                self.resources
                    .leave_profile(&id, &mut power, &mut self.key_blocker);
                self.resources
                    .restore_priorities_for_live(&live_instances, &mut prio);
            }
            logging::info(
                "session",
                "monitoramento pausado; efeitos temporarios liberados",
            );
        }
    }

    pub fn shutdown_release(&mut self) {
        #[cfg(windows)]
        {
            logging::info("shutdown", "iniciando encerramento limpo do CoreShift");
            let mut display = WinDisplayAdapter;
            let mut power = WinPowerPlanAdapter;
            let mut prio = WinPriorityAdapter;
            let mut test = self.display_test.take();
            self.coordinator.set_manual_test_origin(None);
            let active_id = self
                .coordinator
                .active_session()
                .map(|s| s.profile.id.clone());
            let live_instances: HashSet<_> = self
                .coordinator
                .active_session()
                .map(|s| s.instances.iter().cloned().collect())
                .unwrap_or_default();
            let coordinator = &mut self.coordinator;
            let resources = &mut self.resources;
            let key_blocker = &mut self.key_blocker;
            self.shutdown.begin_shutdown(|| {
                if let Some(mut t) = test.take() {
                    let _ = t.cancel(&mut display);
                }
                coordinator.pause_and_release(&mut display);
                if let Some(id) = active_id {
                    resources.leave_profile(&id, &mut power, key_blocker);
                    resources.restore_priorities_for_live(&live_instances, &mut prio);
                }
            });
            let _ = self.log_coordinator_events();
            let _ = self.coordinator.journal().load();
            logging::info(
                "shutdown",
                format!("encerramento concluido | saude={}", read_self_health()),
            );
        }
    }
}
