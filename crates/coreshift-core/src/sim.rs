//! Adaptadores simulados determinísticos com registro de todas as escritas e injeção de falhas.
use crate::{
    profiles::{DisplayMode, MonitorId, ProfileCatalog},
    recovery::{DisplayRecoveryRecord, InstanceId, JournalError, JournalStore},
    sessions::{Clock, DisplayAdapter, DisplayError, DisplaySnapshot, ProcessObservation, ProcessProbe},
};
use std::collections::HashMap;

#[derive(Debug, Default, Clone)]
pub struct SimClock {
    now_ms: u64,
}

impl SimClock {
    pub fn new(start_ms: u64) -> Self {
        Self { now_ms: start_ms }
    }

    pub fn advance_ms(&mut self, delta: u64) {
        self.now_ms += delta;
    }
}

impl Clock for SimClock {
    fn now_ms(&self) -> u64 {
        self.now_ms
    }
}

#[derive(Debug, Default, Clone)]
pub struct SimProcesses {
    pub instances: Vec<InstanceId>,
    pub inconclusive_profiles: Vec<String>,
    /// Campo de foco simulado (ex.: Alt+Tab) para comprovar que foco não altera a decisão de vídeo.
    pub foreground_pid: Option<u32>,
}

impl SimProcesses {
    pub fn launch(&mut self, exe_path: &str, pid: u32, started_at_utc_ns: u64) {
        self.instances
            .push(InstanceId::new(exe_path, pid, started_at_utc_ns));
        self.foreground_pid = Some(pid);
    }

    pub fn close(&mut self, pid: u32, started_at_utc_ns: u64) {
        self.instances
            .retain(|i| !(i.pid == pid && i.started_at_utc_ns == started_at_utc_ns));
        if self.foreground_pid == Some(pid) {
            self.foreground_pid = None;
        }
    }

    pub fn close_all(&mut self) {
        self.instances.clear();
        self.foreground_pid = None;
    }

    pub fn alt_tab(&mut self, other_pid: Option<u32>) {
        self.foreground_pid = other_pid;
    }
}

impl ProcessProbe for SimProcesses {
    fn observe(&self, _catalog: &ProfileCatalog) -> ProcessObservation {
        ProcessObservation {
            instances: self.instances.clone(),
            inconclusive_profiles: self.inconclusive_profiles.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayWrite {
    pub monitor: MonitorId,
    pub from: DisplayMode,
    pub to: DisplayMode,
}

#[derive(Debug, Default, Clone)]
pub struct SimDisplay {
    monitors: HashMap<MonitorId, DisplaySnapshot>,
    persistent_modes: HashMap<MonitorId, DisplayMode>,
    writes: Vec<DisplayWrite>,
    pub fail_next_apply: Option<DisplayError>,
}

impl SimDisplay {
    pub fn add_monitor(
        &mut self,
        monitor: MonitorId,
        active_mode: DisplayMode,
        supported_modes: Vec<DisplayMode>,
    ) {
        self.persistent_modes.insert(monitor.clone(), active_mode);
        self.monitors.insert(
            monitor.clone(),
            DisplaySnapshot {
                monitor,
                active_mode,
                supported_modes,
            },
        );
    }

    pub fn active_mode(&self, monitor: &MonitorId) -> Option<DisplayMode> {
        self.monitors.get(monitor).map(|s| s.active_mode)
    }

    pub fn persistent_mode(&self, monitor: &MonitorId) -> Option<DisplayMode> {
        self.persistent_modes.get(monitor).copied()
    }

    /// Simula alteração externa/manual no monitor sem passar pelo CoreShift.
    pub fn set_external_mode(&mut self, monitor: &MonitorId, mode: DisplayMode) {
        if let Some(slot) = self.monitors.get_mut(monitor) {
            slot.active_mode = mode;
        }
    }

    pub fn writes(&self) -> &[DisplayWrite] {
        &self.writes
    }

    pub fn write_count(&self) -> usize {
        self.writes.len()
    }

    pub fn clear_writes(&mut self) {
        self.writes.clear();
    }
}

impl DisplayAdapter for SimDisplay {
    fn read_display(&self, monitor: &MonitorId) -> Result<DisplaySnapshot, DisplayError> {
        self.monitors
            .get(monitor)
            .cloned()
            .ok_or(DisplayError::Unavailable)
    }

    fn apply_mode(&mut self, monitor: &MonitorId, mode: DisplayMode) -> Result<(), DisplayError> {
        let Some(slot) = self.monitors.get_mut(monitor) else {
            return Err(DisplayError::Unavailable);
        };
        let from = slot.active_mode;
        self.writes.push(DisplayWrite {
            monitor: monitor.clone(),
            from,
            to: mode,
        });
        if let Some(err) = self.fail_next_apply.take() {
            return Err(err);
        }
        if !slot.supported_modes.contains(&mode) {
            return Err(DisplayError::UnsupportedMode(mode));
        }
        slot.active_mode = mode;
        Ok(())
    }

    fn read_persistent_mode(&self, monitor: &MonitorId) -> Result<DisplayMode, DisplayError> {
        self.persistent_modes
            .get(monitor)
            .copied()
            .ok_or(DisplayError::Unavailable)
    }

    fn apply_mode_persistent(
        &mut self,
        monitor: &MonitorId,
        mode: DisplayMode,
        _scaling: crate::profiles::ScalingMode,
    ) -> Result<(), DisplayError> {
        self.apply_mode(monitor, mode)?;
        self.persistent_modes.insert(monitor.clone(), mode);
        Ok(())
    }
}

#[derive(Debug, Default, Clone)]
pub struct SimJournal {
    record: Option<DisplayRecoveryRecord>,
    pub fail_save: bool,
    pub fail_load: Option<JournalError>,
}

impl SimJournal {
    pub fn with_record(record: DisplayRecoveryRecord) -> Self {
        Self {
            record: Some(record),
            fail_save: false,
            fail_load: None,
        }
    }

    pub fn snapshot(&self) -> Option<DisplayRecoveryRecord> {
        self.record.clone()
    }
}

impl JournalStore for SimJournal {
    fn load(&self) -> Result<Option<DisplayRecoveryRecord>, JournalError> {
        if let Some(err) = &self.fail_load {
            return Err(err.clone());
        }
        Ok(self.record.clone())
    }

    fn save(&mut self, record: &DisplayRecoveryRecord) -> Result<(), JournalError> {
        if self.fail_save {
            return Err(JournalError::Io("falha simulada ao gravar diário".into()));
        }
        self.record = Some(record.clone());
        Ok(())
    }

    fn clear(&mut self) -> Result<(), JournalError> {
        self.record = None;
        Ok(())
    }
}
