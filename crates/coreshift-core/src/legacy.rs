//! Importação segura de dados legados do Utility Gamer e guarda de exclusão mútua.
use crate::profiles::{
    DisplayMode, GameProfile, MonitorId, ProfileCatalog, ReturnPolicy, VideoSettings,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoexistenceState {
    Clear,
    LegacyRunning,
    LegacyJournalPending,
}

pub trait CoexistenceGuard {
    fn check(&self) -> CoexistenceState;
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ImportReport {
    pub imported: usize,
    pub skipped_duplicates: usize,
    pub invalid_entries: usize,
}

#[derive(Debug, Clone)]
pub struct LegacyGameEntry {
    pub name: String,
    pub exe_path: String,
    pub monitor_id: String,
    pub width: u32,
    pub height: u32,
    pub hz: u32,
    pub resolution_switch_enabled: Option<bool>,
    pub desktop_return: Option<DisplayMode>,
}

/// Importa perfis legados sem duplicar executáveis já existentes nem sobrescrever edições novas.
/// Preserva a regra do legado: ausência de `ResolutionSwitchEnabled` em JSON antigo herda `true`.
pub fn import_legacy_games(
    catalog: &mut ProfileCatalog,
    entries: &[LegacyGameEntry],
) -> ImportReport {
    let mut report = ImportReport::default();
    for (idx, entry) in entries.iter().enumerate() {
        let return_policy = match entry.desktop_return {
            Some(mode) => ReturnPolicy::Explicit(mode),
            None => ReturnPolicy::Automatic,
        };
        let video = VideoSettings {
            enabled: entry.resolution_switch_enabled.unwrap_or(true),
            monitor: MonitorId::new(if entry.monitor_id.trim().is_empty() {
                "DISPLAY1"
            } else {
                &entry.monitor_id
            }),
            target_mode: DisplayMode::new(entry.width, entry.height, entry.hz),
            scaling: crate::profiles::ScalingMode::DriverDefault,
            persist_during_session: false,
            return_policy,
        };
        let id = format!("legacy-{}", idx + 1);
        match GameProfile::new(id, &entry.name, &entry.exe_path, video) {
            Ok(profile) => match catalog.add(profile) {
                Ok(()) => report.imported += 1,
                Err(_) => report.skipped_duplicates += 1,
            },
            Err(_) => report.invalid_entries += 1,
        }
    }
    report
}
