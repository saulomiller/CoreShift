//! Máquina de estados determinística de monitoramento, sessões de vídeo e recuperação.
use crate::{
    profiles::{
        DisplayMode, GameProfile, MonitorId, ProfileCatalog, ProfileSnapshot, ReturnPolicy,
        ScalingMode, matches_executable,
    },
    recovery::{
        ConflictResolution, DisplayRecoveryRecord, InstanceId, JournalError, JournalStore,
        RecoveryPhase,
    },
};
use std::collections::HashMap;

pub trait Clock {
    fn now_ms(&self) -> u64;
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ProcessObservation {
    pub instances: Vec<InstanceId>,
    /// Perfis que tiveram candidato vivo mas leitura inconclusiva de caminho/criação.
    pub inconclusive_profiles: Vec<String>,
}

pub trait ProcessProbe {
    fn observe(&self, catalog: &ProfileCatalog) -> ProcessObservation;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplaySnapshot {
    pub monitor: MonitorId,
    pub active_mode: DisplayMode,
    pub supported_modes: Vec<DisplayMode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisplayError {
    Unavailable,
    UnsupportedMode(DisplayMode),
    ApplyFailed(String),
}

pub trait DisplayAdapter {
    fn read_display(&self, monitor: &MonitorId) -> Result<DisplaySnapshot, DisplayError>;
    fn apply_mode(&mut self, monitor: &MonitorId, mode: DisplayMode) -> Result<(), DisplayError>;
    fn apply_mode_with_scaling(
        &mut self,
        monitor: &MonitorId,
        mode: DisplayMode,
        _scaling: ScalingMode,
    ) -> Result<(), DisplayError> {
        self.apply_mode(monitor, mode)
    }
    fn read_persistent_mode(&self, _monitor: &MonitorId) -> Result<DisplayMode, DisplayError> {
        Err(DisplayError::Unavailable)
    }
    fn apply_mode_persistent(
        &mut self,
        monitor: &MonitorId,
        mode: DisplayMode,
        scaling: ScalingMode,
    ) -> Result<(), DisplayError> {
        self.apply_mode_with_scaling(monitor, mode, scaling)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveSession {
    pub profile: ProfileSnapshot,
    pub instances: Vec<InstanceId>,
    pub video_managed: bool,
    pub monitor: MonitorId,
    pub previous_mode: Option<DisplayMode>,
    pub applied_mode: Option<DisplayMode>,
    pub return_target: Option<DisplayMode>,
    pub persistent_return_target: Option<DisplayMode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingConflict {
    pub record: DisplayRecoveryRecord,
    pub observed_mode: DisplayMode,
}

/// Estado temporário de preparação pré-abertura (aplica o modo do jogo antes do processo nascer
/// para evitar troca de modo no Alt+Tab, preservando o modo original do desktop para a restauração).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedDesktop {
    pub profile: ProfileSnapshot,
    pub monitor: MonitorId,
    pub previous_mode: DisplayMode,
    pub prepared_mode: DisplayMode,
    pub return_target: DisplayMode,
    pub persistent_return_target: Option<DisplayMode>,
    pub started_at_ms: u64,
    pub expires_at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreparedReleaseReason {
    Cancelled,
    Expired,
    Paused,
    PreemptedByOtherGame,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrepareError {
    MonitoringDisabled,
    VideoDisabled,
    Busy,
    AlreadyPrepared,
    Journal(JournalError),
    Display(DisplayError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoordinatorEvent {
    DesktopPrepared {
        profile_id: String,
        monitor: MonitorId,
        prepared_mode: DisplayMode,
        return_target: DisplayMode,
    },
    PreparedDesktopReleased {
        profile_id: String,
        restored_mode: Option<DisplayMode>,
        reason: PreparedReleaseReason,
    },
    SessionStarted {
        profile_id: String,
        applied_mode: Option<DisplayMode>,
        return_target: Option<DisplayMode>,
    },
    SessionResumedAfterCrash {
        profile_id: String,
    },
    FastRestartTransition {
        profile_id: String,
        new_mode: Option<DisplayMode>,
        preserved_return: Option<DisplayMode>,
    },
    SessionEnded {
        profile_id: String,
        restored_mode: Option<DisplayMode>,
    },
    SessionModeReapplied {
        profile_id: String,
        observed_mode: DisplayMode,
        reapplied_mode: DisplayMode,
    },
    SessionReapplyBudgetExhausted {
        profile_id: String,
        observed_mode: DisplayMode,
    },
    RecoveryRestored {
        monitor: MonitorId,
        mode: DisplayMode,
    },
    RecoveryClearedWithoutWrite {
        monitor: MonitorId,
        reason: &'static str,
    },
    RecoveryConflict {
        monitor: MonitorId,
        observed_mode: DisplayMode,
        return_target: DisplayMode,
    },
    JournalWriteFailed(JournalError),
    JournalBlocked(JournalError),
    DisplayOperationFailed(DisplayError),
}

pub const PREPARE_TIMEOUT_MS: u64 = 180_000;
const MAX_RESTORE_ATTEMPTS: u8 = 4;
const DRIFT_STABILIZE_MS: u64 = 800;
const REAPPLY_WINDOW_MS: u64 = 60_000;
const MAX_REAPPLIES_PER_WINDOW: usize = 3;

pub struct SessionCoordinator<J: JournalStore> {
    journal: J,
    monitoring: bool,
    revision: u64,
    active: Option<ActiveSession>,
    prepared: Option<PreparedDesktop>,
    drift_since_ms: Option<u64>,
    reapply_timestamps_ms: Vec<u64>,
    last_throttle_logged_mode: Option<DisplayMode>,
    pending_restore: Option<(DisplayRecoveryRecord, u8)>,
    pending_conflict: Option<PendingConflict>,
    journal_blocked: Option<JournalError>,
    idle_snapshots: HashMap<MonitorId, DisplayMode>,
    /// Monitor atualmente sob teste manual de 10 s (guarda o modo original para não contaminar idle_snapshots).
    manual_test_origin: Option<(MonitorId, DisplayMode)>,
    events: Vec<CoordinatorEvent>,
}

impl<J: JournalStore> SessionCoordinator<J> {
    pub fn new(journal: J) -> Self {
        Self {
            journal,
            monitoring: true,
            revision: 0,
            active: None,
            prepared: None,
            drift_since_ms: None,
            reapply_timestamps_ms: Vec::new(),
            last_throttle_logged_mode: None,
            pending_restore: None,
            pending_conflict: None,
            journal_blocked: None,
            idle_snapshots: HashMap::new(),
            manual_test_origin: None,
            events: Vec::new(),
        }
    }

    pub fn set_monitoring(&mut self, enabled: bool) {
        self.monitoring = enabled;
    }

    /// Informa ao coordenador se há um teste manual de 10 s ativo em um monitor,
    /// protegendo `idle_snapshots` e transferindo o modo original caso um jogo abra durante o teste.
    pub fn set_manual_test_origin(&mut self, origin: Option<(MonitorId, DisplayMode)>) {
        self.manual_test_origin = origin;
    }

    pub fn prepared_desktop(&self) -> Option<&PreparedDesktop> {
        self.prepared.as_ref()
    }

    pub fn prepared_remaining_ms(&self, clock: &dyn Clock) -> Option<u64> {
        self.prepared
            .as_ref()
            .map(|p| p.expires_at_ms.saturating_sub(clock.now_ms()))
    }

    /// Prepara o desktop no modo do perfil antes da abertura do jogo (ex.: abrir CS2 pela Steam
    /// já em 1920x1440 para manter Alt+Tab instantâneo), gravando a recuperação antes da troca
    /// e preservando o modo original para o encerramento da partida ou expiração do prazo.
    pub fn prepare_desktop(
        &mut self,
        profile: &GameProfile,
        timeout_ms: u64,
        display: &mut dyn DisplayAdapter,
        clock: &dyn Clock,
    ) -> Result<PreparedDesktop, PrepareError> {
        if !self.monitoring {
            return Err(PrepareError::MonitoringDisabled);
        }
        if !profile.video.enabled {
            return Err(PrepareError::VideoDisabled);
        }
        if self.prepared.is_some() {
            return Err(PrepareError::AlreadyPrepared);
        }
        if self.journal_blocked.is_some()
            || self.pending_conflict.is_some()
            || self.pending_restore.is_some()
            || self.active.is_some()
        {
            return Err(PrepareError::Busy);
        }

        let snapshot = profile.snapshot();
        let monitor = snapshot.video.monitor.clone();
        let snap = display
            .read_display(&monitor)
            .map_err(PrepareError::Display)?;
        let target = snapshot.video.target_mode;
        if !snap.supported_modes.contains(&target) {
            let err = DisplayError::UnsupportedMode(target);
            self.events
                .push(CoordinatorEvent::DisplayOperationFailed(err.clone()));
            return Err(PrepareError::Display(err));
        }

        let return_target = match snapshot.video.return_policy {
            ReturnPolicy::Explicit(explicit) => {
                if !snap.supported_modes.contains(&explicit) {
                    let err = DisplayError::UnsupportedMode(explicit);
                    self.events
                        .push(CoordinatorEvent::DisplayOperationFailed(err.clone()));
                    return Err(PrepareError::Display(err));
                }
                explicit
            }
            ReturnPolicy::Automatic => self
                .idle_snapshots
                .get(&monitor)
                .copied()
                .unwrap_or(snap.active_mode),
        };

        let persistent_return_target = if snapshot.video.persist_during_session {
            display.read_persistent_mode(&monitor).ok()
        } else {
            None
        };
        let use_persistent = persistent_return_target.is_some();
        let needs_apply = snap.active_mode != target
            || (use_persistent && persistent_return_target != Some(target));
        let record = DisplayRecoveryRecord {
            revision: self.next_revision(),
            profile_id: snapshot.id.clone(),
            instances: Vec::new(),
            monitor: monitor.clone(),
            previous_mode: snap.active_mode,
            requested_mode: target,
            return_target,
            persistent_return_target,
            phase: if !needs_apply {
                RecoveryPhase::ActiveSession
            } else {
                RecoveryPhase::ApplyingIntent
            },
            observed_conflict_mode: None,
        };

        if let Err(err) = self.journal.save(&record) {
            self.events
                .push(CoordinatorEvent::JournalWriteFailed(err.clone()));
            return Err(PrepareError::Journal(err));
        }

        if needs_apply {
            let apply_res = if use_persistent {
                display.apply_mode_persistent(&monitor, target, snapshot.video.scaling)
            } else {
                display.apply_mode_with_scaling(&monitor, target, snapshot.video.scaling)
            };
            if let Err(err) = apply_res {
                let _ = self.journal.clear();
                self.events
                    .push(CoordinatorEvent::DisplayOperationFailed(err.clone()));
                return Err(PrepareError::Display(err));
            }
            match display.read_display(&monitor) {
                Ok(after) if after.active_mode == target => {
                    let mut confirmed = record;
                    confirmed.phase = RecoveryPhase::ActiveSession;
                    confirmed.revision = self.next_revision();
                    let _ = self.journal.save(&confirmed);
                }
                Ok(_) => {
                    let _ = self.journal.clear();
                    let err = DisplayError::ApplyFailed("modo preparado não confirmado".into());
                    self.events
                        .push(CoordinatorEvent::DisplayOperationFailed(err.clone()));
                    return Err(PrepareError::Display(err));
                }
                Err(err) => {
                    self.events
                        .push(CoordinatorEvent::DisplayOperationFailed(err.clone()));
                    return Err(PrepareError::Display(err));
                }
            }
        }

        let now = clock.now_ms();
        let prepared = PreparedDesktop {
            profile: snapshot.clone(),
            monitor: monitor.clone(),
            previous_mode: snap.active_mode,
            prepared_mode: target,
            return_target,
            persistent_return_target,
            started_at_ms: now,
            expires_at_ms: now.saturating_add(timeout_ms.max(1_000)),
        };
        self.prepared = Some(prepared.clone());
        self.events.push(CoordinatorEvent::DesktopPrepared {
            profile_id: snapshot.id,
            monitor,
            prepared_mode: target,
            return_target,
        });
        Ok(prepared)
    }

    /// Cancela o preparo pré-abertura e devolve imediatamente o desktop original.
    pub fn cancel_prepared_desktop(&mut self, display: &mut dyn DisplayAdapter) -> bool {
        if self.prepared.is_none() {
            return false;
        }
        self.release_prepared(PreparedReleaseReason::Cancelled, display)
    }

    fn release_prepared(
        &mut self,
        reason: PreparedReleaseReason,
        display: &mut dyn DisplayAdapter,
    ) -> bool {
        let Some(prep) = self.prepared.take() else {
            return false;
        };
        let record = DisplayRecoveryRecord {
            revision: self.next_revision(),
            profile_id: prep.profile.id.clone(),
            instances: Vec::new(),
            monitor: prep.monitor.clone(),
            previous_mode: prep.previous_mode,
            requested_mode: prep.prepared_mode,
            return_target: prep.return_target,
            persistent_return_target: prep.persistent_return_target,
            phase: RecoveryPhase::Restoring,
            observed_conflict_mode: None,
        };
        let _ = self.journal.save(&record);
        let persistent_ok = Self::is_persistent_restored(&record, display);
        match display.read_display(&prep.monitor) {
            Ok(snap) if snap.active_mode == prep.return_target && persistent_ok => {
                let _ = self.journal.clear();
                self.idle_snapshots.insert(prep.monitor, prep.return_target);
                self.events.push(CoordinatorEvent::PreparedDesktopReleased {
                    profile_id: prep.profile.id,
                    restored_mode: Some(prep.return_target),
                    reason,
                });
                true
            }
            Ok(snap) if snap.active_mode != prep.prepared_mode && snap.active_mode != prep.return_target => {
                self.enter_conflict(record, snap.active_mode);
                false
            }
            Ok(_) => {
                let ok = self.attempt_restore_record(record, display, 0);
                if ok {
                    self.events.push(CoordinatorEvent::PreparedDesktopReleased {
                        profile_id: prep.profile.id,
                        restored_mode: Some(prep.return_target),
                        reason,
                    });
                }
                ok
            }
            Err(err) => {
                self.pending_restore = Some((record, 1));
                self.events
                    .push(CoordinatorEvent::DisplayOperationFailed(err));
                false
            }
        }
    }

    /// Pausa o monitoramento ou prepara o encerramento, restaurando imediatamente qualquer sessão ativa ou preparo.
    pub fn pause_and_release(&mut self, display: &mut dyn DisplayAdapter) {
        self.monitoring = false;
        if self.prepared.is_some() {
            self.release_prepared(PreparedReleaseReason::Paused, display);
            return;
        }
        let Some(ended) = self.active.take() else {
            return;
        };
        if !ended.video_managed {
            self.events.push(CoordinatorEvent::SessionEnded {
                profile_id: ended.profile.id,
                restored_mode: None,
            });
            return;
        }
        let (Some(previous_mode), Some(applied_mode), Some(return_target)) =
            (ended.previous_mode, ended.applied_mode, ended.return_target)
        else {
            let _ = self.journal.clear();
            return;
        };
        let record = DisplayRecoveryRecord {
            revision: self.next_revision(),
            profile_id: ended.profile.id.clone(),
            instances: Vec::new(),
            monitor: ended.monitor.clone(),
            previous_mode,
            requested_mode: applied_mode,
            return_target,
            persistent_return_target: ended.persistent_return_target,
            phase: RecoveryPhase::Restoring,
            observed_conflict_mode: None,
        };
        let _ = self.journal.save(&record);
        let persistent_ok = Self::is_persistent_restored(&record, display);
        match display.read_display(&ended.monitor) {
            Ok(snap) if snap.active_mode == return_target && persistent_ok => {
                let _ = self.journal.clear();
                self.idle_snapshots.insert(ended.monitor, return_target);
                self.events.push(CoordinatorEvent::SessionEnded {
                    profile_id: ended.profile.id,
                    restored_mode: Some(return_target),
                });
            }
            Ok(snap) if snap.active_mode != applied_mode && snap.active_mode != return_target => {
                self.enter_conflict(record, snap.active_mode);
            }
            Ok(_) => {
                if self.attempt_restore_record(record, display, 0) {
                    self.events.push(CoordinatorEvent::SessionEnded {
                        profile_id: ended.profile.id,
                        restored_mode: Some(return_target),
                    });
                }
            }
            Err(err) => {
                self.pending_restore = Some((record, 1));
                self.events
                    .push(CoordinatorEvent::DisplayOperationFailed(err));
            }
        }
    }

    pub fn is_monitoring(&self) -> bool {
        self.monitoring
    }

    pub fn active_session(&self) -> Option<&ActiveSession> {
        self.active.as_ref()
    }

    pub fn pending_conflict(&self) -> Option<&PendingConflict> {
        self.pending_conflict.as_ref()
    }

    /// Indica se há preparo pré-abertura, estabilização de divergência ou tentativa de restauração aguardando o próximo ciclo.
    pub fn has_pending_work(&self) -> bool {
        self.prepared.is_some() || self.drift_since_ms.is_some() || self.pending_restore.is_some()
    }

    pub fn is_journal_blocked(&self) -> bool {
        self.journal_blocked.is_some()
    }

    pub fn idle_mode(&self, monitor: &MonitorId) -> Option<DisplayMode> {
        self.idle_snapshots.get(monitor).copied()
    }

    pub fn drain_events(&mut self) -> Vec<CoordinatorEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn journal(&self) -> &J {
        &self.journal
    }

    fn next_revision(&mut self) -> u64 {
        self.revision += 1;
        self.revision
    }

    /// Reconcilia um diário salvo em disco ao abrir o CoreShift (inclusive após queda).
    pub fn reconcile_startup(
        &mut self,
        catalog: &ProfileCatalog,
        probe: &dyn ProcessProbe,
        display: &mut dyn DisplayAdapter,
    ) {
        let record = match self.journal.load() {
            Ok(Some(rec)) => rec,
            Ok(None) => return,
            Err(err) => {
                self.journal_blocked = Some(err.clone());
                self.events.push(CoordinatorEvent::JournalBlocked(err));
                return;
            }
        };

        self.revision = self.revision.max(record.revision);

        if record.phase == RecoveryPhase::Conflict {
            let observed = record
                .observed_conflict_mode
                .unwrap_or(record.previous_mode);
            self.pending_conflict = Some(PendingConflict {
                record: record.clone(),
                observed_mode: observed,
            });
            self.events.push(CoordinatorEvent::RecoveryConflict {
                monitor: record.monitor,
                observed_mode: observed,
                return_target: record.return_target,
            });
            return;
        }

        let obs = probe.observe(catalog);
        let still_alive: Vec<InstanceId> = if record.instances.is_empty() {
            // Diário gravado durante "Preparar desktop" antes do processo nascer: se o jogo abriu
            // enquanto o CoreShift estava fechado, adota as instâncias vivas desse perfil.
            catalog
                .get(&record.profile_id)
                .map(|p| {
                    let norm = p.normalized_exe_path();
                    obs.instances
                        .iter()
                        .filter(|inst| matches_executable(&norm, &inst.exe_path))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default()
        } else {
            obs.instances
                .iter()
                .filter(|inst| record.instances.contains(inst))
                .cloned()
                .collect()
        };
        let inconclusive = obs
            .inconclusive_profiles
            .iter()
            .any(|id| id == &record.profile_id);

        let snap = match display.read_display(&record.monitor) {
            Ok(s) => s,
            Err(err) => {
                self.pending_restore = Some((record, 0));
                self.events
                    .push(CoordinatorEvent::DisplayOperationFailed(err));
                return;
            }
        };

        // Caso 1: mesma instância continua viva e modo do perfil ainda ativo -> retomar sem escrita.
        if (!still_alive.is_empty() || inconclusive) && snap.active_mode == record.requested_mode {
            let snapshot = catalog
                .get(&record.profile_id)
                .map(|p| p.snapshot())
                .unwrap_or_else(|| ProfileSnapshot {
                    id: record.profile_id.clone(),
                    name: record.profile_id.clone(),
                    normalized_exe_path: record
                        .instances
                        .first()
                        .map(|i| i.exe_path.clone())
                        .unwrap_or_default(),
                    process_name: record.profile_id.clone(),
                    video: crate::profiles::VideoSettings {
                        enabled: true,
                        monitor: record.monitor.clone(),
                        target_mode: record.requested_mode,
                        scaling: ScalingMode::DriverDefault,
                        persist_during_session: record.persistent_return_target.is_some(),
                        return_policy: ReturnPolicy::Explicit(record.return_target),
                    },
                });
            let instances = if still_alive.is_empty() {
                record.instances.clone()
            } else {
                still_alive
            };
            if record.phase == RecoveryPhase::ApplyingIntent {
                let mut confirmed = record.clone();
                confirmed.phase = RecoveryPhase::ActiveSession;
                confirmed.revision = self.next_revision();
                confirmed.instances = instances.clone();
                let _ = self.journal.save(&confirmed);
            }
            self.active = Some(ActiveSession {
                profile: snapshot,
                instances,
                video_managed: true,
                monitor: record.monitor.clone(),
                previous_mode: Some(record.previous_mode),
                applied_mode: Some(record.requested_mode),
                return_target: Some(record.return_target),
                persistent_return_target: record.persistent_return_target,
            });
            self.events.push(CoordinatorEvent::SessionResumedAfterCrash {
                profile_id: record.profile_id,
            });
            return;
        }

        // Caso 2: queda antes de confirmar aplicação (ApplyingIntent).
        // A intenção sozinha não comprova troca nem autoriza impor retorno fixo diferente do modo encontrado.
        if record.phase == RecoveryPhase::ApplyingIntent {
            let proved_applied = snap.active_mode == record.requested_mode
                && record.requested_mode != record.previous_mode;
            let persistent_drifted = !Self::is_persistent_restored(&record, display);
            if !proved_applied && !persistent_drifted {
                let _ = self.journal.clear();
                self.idle_snapshots
                    .insert(record.monitor.clone(), snap.active_mode);
                self.events
                    .push(CoordinatorEvent::RecoveryClearedWithoutWrite {
                        monitor: record.monitor,
                        reason: "intencao_nao_comprovada",
                    });
                return;
            }
        }

        // Caso 3: jogo já fechado (ou em Restoring) -> conferir modo atual e persistente antes de escrever.
        if snap.active_mode == record.return_target && Self::is_persistent_restored(&record, display)
        {
            let _ = self.journal.clear();
            self.idle_snapshots
                .insert(record.monitor.clone(), snap.active_mode);
            self.events
                .push(CoordinatorEvent::RecoveryClearedWithoutWrite {
                    monitor: record.monitor,
                    reason: "retorno_ja_alcancado",
                });
            return;
        }

        if snap.active_mode == record.requested_mode || snap.active_mode == record.return_target {
            self.attempt_restore_record(record, display, 0);
            return;
        }

        // Caso 4: terceiro modo encontrado -> conflito; preservar e aguardar escolha do usuário.
        self.enter_conflict(record, snap.active_mode);
    }

    /// Executa um ciclo determinístico de observação e controle.
    pub fn poll(
        &mut self,
        catalog: &ProfileCatalog,
        probe: &dyn ProcessProbe,
        display: &mut dyn DisplayAdapter,
        _clock: &dyn Clock,
    ) {
        if self.journal_blocked.is_some() || self.pending_conflict.is_some() {
            return;
        }

        if let Some((rec, attempts)) = self.pending_restore.take() {
            if attempts < MAX_RESTORE_ATTEMPTS {
                self.attempt_restore_record(rec, display, attempts);
            } else {
                let observed = display
                    .read_display(&rec.monitor)
                    .map(|s| s.active_mode)
                    .unwrap_or(rec.requested_mode);
                self.enter_conflict(rec, observed);
            }
            if self.pending_restore.is_some() || self.pending_conflict.is_some() {
                return;
            }
        }

        if !self.monitoring {
            return;
        }

        let obs = probe.observe(catalog);

        if self.active.is_some() {
            self.poll_active_session(catalog, &obs, display, _clock);
            return;
        }

        // Se houver desktop preparado, prioriza a detecção do perfil preparado antes de expirar.
        if let Some(prep) = self.prepared.as_ref() {
            let matched_prep: Vec<InstanceId> = obs
                .instances
                .iter()
                .filter(|inst| {
                    matches_executable(&prep.profile.normalized_exe_path, &inst.exe_path)
                })
                .cloned()
                .collect();
            if !matched_prep.is_empty() {
                let prep = self.prepared.take().unwrap();
                let snapshot = catalog
                    .get(&prep.profile.id)
                    .filter(|p| p.video.enabled && p.video.monitor == prep.monitor)
                    .map(|p| p.snapshot())
                    .unwrap_or(prep.profile);
                self.start_session_with_origin(
                    snapshot,
                    matched_prep,
                    Some(prep.previous_mode),
                    Some(prep.return_target),
                    prep.persistent_return_target,
                    false,
                    display,
                );
                return;
            }
        }

        // Fora de sessão: procurar qualquer outro perfil com instância viva.
        for profile in catalog.iter() {
            let norm = profile.normalized_exe_path();
            let matched: Vec<InstanceId> = obs
                .instances
                .iter()
                .filter(|inst| matches_executable(&norm, &inst.exe_path))
                .cloned()
                .collect();
            if !matched.is_empty() {
                let snapshot = profile.snapshot();
                if let Some(prep) = self.prepared.take() {
                    if snapshot.video.enabled && snapshot.video.monitor == prep.monitor {
                        let inherited_return = match snapshot.video.return_policy {
                            ReturnPolicy::Explicit(explicit) => Some(explicit),
                            ReturnPolicy::Automatic => Some(prep.return_target),
                        };
                        self.start_session_with_origin(
                            snapshot,
                            matched,
                            Some(prep.previous_mode),
                            inherited_return,
                            prep.persistent_return_target,
                            false,
                            display,
                        );
                        return;
                    }
                    self.prepared = Some(prep);
                    self.release_prepared(PreparedReleaseReason::PreemptedByOtherGame, display);
                }
                if let Some((test_mon, test_orig)) = self.manual_test_origin.clone()
                    && snapshot.video.enabled
                    && snapshot.video.monitor == test_mon
                {
                    let inherited_return = match snapshot.video.return_policy {
                        ReturnPolicy::Explicit(explicit) => Some(explicit),
                        ReturnPolicy::Automatic => Some(test_orig),
                    };
                    self.manual_test_origin = None;
                    self.start_session_with_origin(
                        snapshot,
                        matched,
                        Some(test_orig),
                        inherited_return,
                        None,
                        false,
                        display,
                    );
                    return;
                }
                self.start_session(snapshot, matched, None, None, display);
                return;
            }
        }

        // Nenhum jogo aberto: verifica expiração do preparo pré-abertura, se existir.
        if self
            .prepared
            .as_ref()
            .is_some_and(|p| _clock.now_ms() >= p.expires_at_ms)
        {
            self.release_prepared(PreparedReleaseReason::Expired, display);
            return;
        }

        // Nenhum jogo aberto: atualizar fotografia ociosa dos monitores não preparados nem em teste (0 escritas).
        let prepared_monitor = self.prepared.as_ref().map(|p| p.monitor.clone());
        let tested_monitor = self.manual_test_origin.as_ref().map(|(m, _)| m.clone());
        for profile in catalog.iter() {
            if profile.video.enabled
                && prepared_monitor.as_ref() != Some(&profile.video.monitor)
                && tested_monitor.as_ref() != Some(&profile.video.monitor)
                && let Ok(snap) = display.read_display(&profile.video.monitor)
            {
                self.idle_snapshots
                    .insert(profile.video.monitor.clone(), snap.active_mode);
            }
        }
    }

    /// Resolve explicitamente um conflito de recuperação após escolha do usuário.
    pub fn resolve_conflict(
        &mut self,
        choice: ConflictResolution,
        display: &mut dyn DisplayAdapter,
    ) -> Result<(), DisplayError> {
        let Some(conflict) = self.pending_conflict.take() else {
            return Ok(());
        };
        match choice {
            ConflictResolution::KeepCurrent => {
                let _ = self.journal.clear();
                self.idle_snapshots
                    .insert(conflict.record.monitor.clone(), conflict.observed_mode);
                self.events
                    .push(CoordinatorEvent::RecoveryClearedWithoutWrite {
                        monitor: conflict.record.monitor,
                        reason: "usuario_preservou_modo",
                    });
                Ok(())
            }
            ConflictResolution::RestoreSavedTarget => {
                let snap = display.read_display(&conflict.record.monitor)?;
                if !snap.supported_modes.contains(&conflict.record.return_target) {
                    let err = DisplayError::UnsupportedMode(conflict.record.return_target);
                    self.pending_conflict = Some(conflict);
                    self.events
                        .push(CoordinatorEvent::DisplayOperationFailed(err.clone()));
                    return Err(err);
                }
                let persistent_ok = Self::is_persistent_restored(&conflict.record, display);
                if snap.active_mode != conflict.record.return_target || !persistent_ok {
                    let apply_res = match conflict.record.persistent_return_target {
                        Some(orig_persistent) if orig_persistent == conflict.record.return_target => {
                            display.apply_mode_persistent(
                                &conflict.record.monitor,
                                conflict.record.return_target,
                                ScalingMode::DriverDefault,
                            )
                        }
                        Some(orig_persistent) => display
                            .apply_mode_persistent(
                                &conflict.record.monitor,
                                orig_persistent,
                                ScalingMode::DriverDefault,
                            )
                            .and_then(|()| {
                                display.apply_mode(
                                    &conflict.record.monitor,
                                    conflict.record.return_target,
                                )
                            }),
                        None => display
                            .apply_mode(&conflict.record.monitor, conflict.record.return_target),
                    };
                    if let Err(err) = apply_res {
                        self.pending_conflict = Some(conflict);
                        self.events
                            .push(CoordinatorEvent::DisplayOperationFailed(err.clone()));
                        return Err(err);
                    }
                    let confirmed = display.read_display(&conflict.record.monitor)?;
                    if confirmed.active_mode != conflict.record.return_target
                        || !Self::is_persistent_restored(&conflict.record, display)
                    {
                        let err = DisplayError::ApplyFailed("retorno não confirmado".into());
                        self.pending_conflict = Some(conflict);
                        self.events
                            .push(CoordinatorEvent::DisplayOperationFailed(err.clone()));
                        return Err(err);
                    }
                }
                let _ = self.journal.clear();
                self.idle_snapshots.insert(
                    conflict.record.monitor.clone(),
                    conflict.record.return_target,
                );
                self.events.push(CoordinatorEvent::RecoveryRestored {
                    monitor: conflict.record.monitor,
                    mode: conflict.record.return_target,
                });
                Ok(())
            }
        }
    }

    fn start_session(
        &mut self,
        snapshot: ProfileSnapshot,
        instances: Vec<InstanceId>,
        preserved_return: Option<DisplayMode>,
        preserved_persistent_return: Option<DisplayMode>,
        display: &mut dyn DisplayAdapter,
    ) {
        let is_fast_restart = preserved_return.is_some();
        self.start_session_with_origin(
            snapshot,
            instances,
            None,
            preserved_return,
            preserved_persistent_return,
            is_fast_restart,
            display,
        );
    }

    fn start_session_with_origin(
        &mut self,
        snapshot: ProfileSnapshot,
        instances: Vec<InstanceId>,
        origin_previous_mode: Option<DisplayMode>,
        preserved_return: Option<DisplayMode>,
        preserved_persistent_return: Option<DisplayMode>,
        is_fast_restart: bool,
        display: &mut dyn DisplayAdapter,
    ) {
        if !snapshot.video.enabled {
            self.active = Some(ActiveSession {
                monitor: snapshot.video.monitor.clone(),
                profile: snapshot.clone(),
                instances,
                video_managed: false,
                previous_mode: None,
                applied_mode: None,
                return_target: None,
                persistent_return_target: None,
            });
            self.events.push(CoordinatorEvent::SessionStarted {
                profile_id: snapshot.id,
                applied_mode: None,
                return_target: None,
            });
            return;
        }

        let monitor = snapshot.video.monitor.clone();
        let snap = match display.read_display(&monitor) {
            Ok(s) => s,
            Err(err) => {
                self.events
                    .push(CoordinatorEvent::DisplayOperationFailed(err));
                return;
            }
        };

        let target = snapshot.video.target_mode;
        if !snap.supported_modes.contains(&target) {
            self.events.push(CoordinatorEvent::DisplayOperationFailed(
                DisplayError::UnsupportedMode(target),
            ));
            return;
        }

        let return_target = match preserved_return {
            Some(existing) => {
                if !snap.supported_modes.contains(&existing) {
                    self.events.push(CoordinatorEvent::DisplayOperationFailed(
                        DisplayError::UnsupportedMode(existing),
                    ));
                    return;
                }
                existing
            }
            None => match snapshot.video.return_policy {
                ReturnPolicy::Explicit(explicit) => {
                    if !snap.supported_modes.contains(&explicit) {
                        self.events.push(CoordinatorEvent::DisplayOperationFailed(
                            DisplayError::UnsupportedMode(explicit),
                        ));
                        return;
                    }
                    explicit
                }
                ReturnPolicy::Automatic => self
                    .idle_snapshots
                    .get(&monitor)
                    .copied()
                    .unwrap_or(snap.active_mode),
            },
        };

        let previous_mode = origin_previous_mode.unwrap_or(snap.active_mode);
        let persistent_return_target = preserved_persistent_return.or_else(|| {
            if snapshot.video.persist_during_session {
                display.read_persistent_mode(&monitor).ok()
            } else {
                None
            }
        });
        let use_persistent = persistent_return_target.is_some();
        let needs_apply = snap.active_mode != target
            || (use_persistent && display.read_persistent_mode(&monitor).ok() != Some(target));
        let record = DisplayRecoveryRecord {
            revision: self.next_revision(),
            profile_id: snapshot.id.clone(),
            instances: instances.clone(),
            monitor: monitor.clone(),
            previous_mode,
            requested_mode: target,
            return_target,
            persistent_return_target,
            phase: if !needs_apply {
                RecoveryPhase::ActiveSession
            } else {
                RecoveryPhase::ApplyingIntent
            },
            observed_conflict_mode: None,
        };

        // Guardar a recuperação ANTES de qualquer alteração de vídeo.
        if let Err(err) = self.journal.save(&record) {
            self.events.push(CoordinatorEvent::JournalWriteFailed(err));
            return;
        }

        if needs_apply {
            let apply_res = if use_persistent {
                display.apply_mode_persistent(&monitor, target, snapshot.video.scaling)
            } else {
                display.apply_mode_with_scaling(&monitor, target, snapshot.video.scaling)
            };
            if let Err(err) = apply_res {
                let _ = self.journal.clear();
                self.events
                    .push(CoordinatorEvent::DisplayOperationFailed(err));
                return;
            }
            match display.read_display(&monitor) {
                Ok(after) if after.active_mode == target => {
                    let mut confirmed = record;
                    confirmed.phase = RecoveryPhase::ActiveSession;
                    confirmed.revision = self.next_revision();
                    let _ = self.journal.save(&confirmed);
                }
                Ok(_) => {
                    let _ = self.journal.clear();
                    self.events.push(CoordinatorEvent::DisplayOperationFailed(
                        DisplayError::ApplyFailed("modo aplicado não confirmado".into()),
                    ));
                    return;
                }
                Err(err) => {
                    self.events
                        .push(CoordinatorEvent::DisplayOperationFailed(err));
                    return;
                }
            }
        }

        self.active = Some(ActiveSession {
            profile: snapshot.clone(),
            instances,
            video_managed: true,
            monitor,
            previous_mode: Some(previous_mode),
            applied_mode: Some(target),
            return_target: Some(return_target),
            persistent_return_target,
        });

        if is_fast_restart {
            self.events.push(CoordinatorEvent::FastRestartTransition {
                profile_id: snapshot.id,
                new_mode: Some(target),
                preserved_return: Some(return_target),
            });
        } else {
            self.events.push(CoordinatorEvent::SessionStarted {
                profile_id: snapshot.id,
                applied_mode: Some(target),
                return_target: Some(return_target),
            });
        }
    }

    fn poll_active_session(
        &mut self,
        catalog: &ProfileCatalog,
        obs: &ProcessObservation,
        display: &mut dyn DisplayAdapter,
        clock: &dyn Clock,
    ) {
        let Some(current) = self.active.as_ref() else {
            return;
        };
        let profile_id = current.profile.id.clone();
        let norm_exe = current.profile.normalized_exe_path.clone();
        let inconclusive = obs
            .inconclusive_profiles
            .iter()
            .any(|id| id == &profile_id);

        let live: Vec<InstanceId> = obs
            .instances
            .iter()
            .filter(|inst| matches_executable(&norm_exe, &inst.exe_path))
            .cloned()
            .collect();

        let has_overlap = current
            .instances
            .iter()
            .any(|existing| live.contains(existing));

        // 1. Mesma sessão continua viva (sobreposição de instâncias ou leitura inconclusiva).
        if has_overlap || inconclusive {
            if !live.is_empty()
                && let Some(session) = self.active.as_mut()
                && session.instances != live
            {
                session.instances = live;
                if session.video_managed
                    && let (Some(prev), Some(applied), Some(ret)) = (
                        session.previous_mode,
                        session.applied_mode,
                        session.return_target,
                    )
                {
                    let rev = self.revision + 1;
                    self.revision = rev;
                    let updated = DisplayRecoveryRecord {
                        revision: rev,
                        profile_id: session.profile.id.clone(),
                        instances: session.instances.clone(),
                        monitor: session.monitor.clone(),
                        previous_mode: prev,
                        requested_mode: applied,
                        return_target: ret,
                        persistent_return_target: session.persistent_return_target,
                        phase: RecoveryPhase::ActiveSession,
                        observed_conflict_mode: None,
                    };
                    let _ = self.journal.save(&updated);
                }
            }

            // Detecta divergência externa de vídeo durante a partida (ex.: jogo em tela cheia ou DWM
            // revertendo o desktop ao dar Alt+Tab). Aguarda 800 ms de estabilidade e reaplica com
            // orçamento limitado (3x por minuto). Quando o modo está estável, faz 0 escritas.
            if let Some(session) = self.active.as_ref()
                && session.video_managed
                && let Some(expected_mode) = session.applied_mode
                && let Ok(snap) = display.read_display(&session.monitor)
            {
                if snap.active_mode == expected_mode {
                    self.drift_since_ms = None;
                    self.last_throttle_logged_mode = None;
                } else {
                    let now = clock.now_ms();
                    let since = *self.drift_since_ms.get_or_insert(now);
                    if now.saturating_sub(since) >= DRIFT_STABILIZE_MS {
                        self.reapply_timestamps_ms
                            .retain(|&ts| now.saturating_sub(ts) < REAPPLY_WINDOW_MS);
                        if self.reapply_timestamps_ms.len() < MAX_REAPPLIES_PER_WINDOW {
                            let monitor = session.monitor.clone();
                            let pid = session.profile.id.clone();
                            let scaling = session.profile.video.scaling;
                            let persist = session.persistent_return_target.is_some();
                            self.drift_since_ms = None;
                            self.last_throttle_logged_mode = None;
                            self.reapply_timestamps_ms.push(now);
                            let apply_res = if persist {
                                display.apply_mode_persistent(&monitor, expected_mode, scaling)
                            } else {
                                display.apply_mode_with_scaling(&monitor, expected_mode, scaling)
                            };
                            if apply_res.is_ok()
                                && display
                                    .read_display(&monitor)
                                    .is_ok_and(|after| after.active_mode == expected_mode)
                            {
                                self.events.push(CoordinatorEvent::SessionModeReapplied {
                                    profile_id: pid,
                                    observed_mode: snap.active_mode,
                                    reapplied_mode: expected_mode,
                                });
                            }
                        } else {
                            let pid = session.profile.id.clone();
                            self.drift_since_ms = None;
                            if self.last_throttle_logged_mode != Some(snap.active_mode) {
                                self.last_throttle_logged_mode = Some(snap.active_mode);
                                self.events
                                    .push(CoordinatorEvent::SessionReapplyBudgetExhausted {
                                        profile_id: pid,
                                        observed_mode: snap.active_mode,
                                    });
                            }
                        }
                    }
                }
            }
            return;
        }

        self.drift_since_ms = None;
        self.reapply_timestamps_ms.clear();
        self.last_throttle_logged_mode = None;

        // 2. Reinício rápido: todas as instâncias anteriores foram substituídas por novas.
        if !live.is_empty() {
            let prev_session = self.active.take().unwrap();
            let updated_snapshot = catalog
                .get(&prev_session.profile.id)
                .map(|p| p.snapshot())
                .unwrap_or(prev_session.profile);
            self.start_session(
                updated_snapshot,
                live,
                prev_session.return_target,
                prev_session.persistent_return_target,
                display,
            );
            return;
        }

        // 3. Última instância encerrou: devolver o desktop e manter monitoramento armado.
        let ended = self.active.take().unwrap();
        if !ended.video_managed {
            self.events.push(CoordinatorEvent::SessionEnded {
                profile_id: ended.profile.id,
                restored_mode: None,
            });
            return;
        }

        let (Some(previous_mode), Some(applied_mode), Some(return_target)) =
            (ended.previous_mode, ended.applied_mode, ended.return_target)
        else {
            let _ = self.journal.clear();
            self.events.push(CoordinatorEvent::SessionEnded {
                profile_id: ended.profile.id,
                restored_mode: None,
            });
            return;
        };

        let record = DisplayRecoveryRecord {
            revision: self.next_revision(),
            profile_id: ended.profile.id.clone(),
            instances: Vec::new(),
            monitor: ended.monitor.clone(),
            previous_mode,
            requested_mode: applied_mode,
            return_target,
            persistent_return_target: ended.persistent_return_target,
            phase: RecoveryPhase::Restoring,
            observed_conflict_mode: None,
        };
        let _ = self.journal.save(&record);

        let snap = match display.read_display(&ended.monitor) {
            Ok(s) => s,
            Err(err) => {
                self.pending_restore = Some((record, 1));
                self.events
                    .push(CoordinatorEvent::DisplayOperationFailed(err));
                return;
            }
        };

        if snap.active_mode == return_target && Self::is_persistent_restored(&record, display) {
            let _ = self.journal.clear();
            self.idle_snapshots.insert(ended.monitor, return_target);
            self.events.push(CoordinatorEvent::SessionEnded {
                profile_id: ended.profile.id,
                restored_mode: Some(return_target),
            });
            return;
        }

        if snap.active_mode != applied_mode && snap.active_mode != return_target {
            self.enter_conflict(record, snap.active_mode);
            return;
        }

        if self.attempt_restore_record(record, display, 0) {
            self.events.push(CoordinatorEvent::SessionEnded {
                profile_id: ended.profile.id,
                restored_mode: Some(return_target),
            });
        }
    }

    fn is_persistent_restored(record: &DisplayRecoveryRecord, display: &dyn DisplayAdapter) -> bool {
        match record.persistent_return_target {
            None => true,
            Some(orig) => {
                matches!(display.read_persistent_mode(&record.monitor), Ok(cur) if cur == orig)
            }
        }
    }

    fn attempt_restore_record(
        &mut self,
        record: DisplayRecoveryRecord,
        display: &mut dyn DisplayAdapter,
        attempts: u8,
    ) -> bool {
        let apply_res = match record.persistent_return_target {
            Some(orig_persistent) if orig_persistent == record.return_target => display
                .apply_mode_persistent(
                    &record.monitor,
                    record.return_target,
                    ScalingMode::DriverDefault,
                ),
            Some(orig_persistent) => display
                .apply_mode_persistent(
                    &record.monitor,
                    orig_persistent,
                    ScalingMode::DriverDefault,
                )
                .and_then(|()| display.apply_mode(&record.monitor, record.return_target)),
            None => display.apply_mode(&record.monitor, record.return_target),
        };
        if let Err(err) = apply_res {
            self.pending_restore = Some((record, attempts + 1));
            self.events
                .push(CoordinatorEvent::DisplayOperationFailed(err));
            return false;
        }
        match display.read_display(&record.monitor) {
            Ok(after)
                if after.active_mode == record.return_target
                    && Self::is_persistent_restored(&record, display) =>
            {
                let _ = self.journal.clear();
                self.idle_snapshots
                    .insert(record.monitor.clone(), record.return_target);
                self.events.push(CoordinatorEvent::RecoveryRestored {
                    monitor: record.monitor,
                    mode: record.return_target,
                });
                true
            }
            Ok(_) => {
                self.pending_restore = Some((record, attempts + 1));
                self.events.push(CoordinatorEvent::DisplayOperationFailed(
                    DisplayError::ApplyFailed("restauração não confirmada".into()),
                ));
                false
            }
            Err(err) => {
                self.pending_restore = Some((record, attempts + 1));
                self.events
                    .push(CoordinatorEvent::DisplayOperationFailed(err));
                false
            }
        }
    }

    fn enter_conflict(&mut self, mut record: DisplayRecoveryRecord, observed: DisplayMode) {
        record.phase = RecoveryPhase::Conflict;
        record.observed_conflict_mode = Some(observed);
        record.revision = self.next_revision();
        let _ = self.journal.save(&record);
        self.events.push(CoordinatorEvent::RecoveryConflict {
            monitor: record.monitor.clone(),
            observed_mode: observed,
            return_target: record.return_target,
        });
        self.pending_conflict = Some(PendingConflict {
            record,
            observed_mode: observed,
        });
    }
}
