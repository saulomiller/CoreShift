//! Guarda de coexistência: impede que Utility Gamer (legado) e CoreShift controlem os mesmos recursos.
use coreshift_core::{
    legacy::{CoexistenceGuard, CoexistenceState},
    profiles::{DisplayMode, GameProfile, MonitorId, ProfileCatalog, ReturnPolicy, VideoSettings},
    sessions::ProcessProbe,
};
use std::{env, path::PathBuf};

#[derive(Debug, Default)]
pub struct WinCoexistenceGuard;

impl WinCoexistenceGuard {
    fn legacy_migration_pending() -> bool {
        let Some(local) = env::var_os("LOCALAPPDATA").map(PathBuf::from) else {
            return false;
        };
        [
            local.join("UtilityGamer").join("recovery.json.migration-pending"),
            local
                .join("UtilityGamer")
                .join("UtilityGamer")
                .join("recovery.json.migration-pending"),
        ]
        .iter()
        .any(|p| p.exists())
    }

    #[cfg(windows)]
    fn legacy_process_running() -> bool {
        let mut catalog = ProfileCatalog::new();
        let video = VideoSettings {
            enabled: false,
            monitor: MonitorId::new("PRIMARY"),
            target_mode: DisplayMode::new(1920, 1080, 60),
            scaling: coreshift_core::profiles::ScalingMode::DriverDefault,
            persist_during_session: false,
            return_policy: ReturnPolicy::Automatic,
        };
        if let Ok(p) = GameProfile::new("legacy-ug", "Utility Gamer", "UtilityGamer.exe", video.clone()) {
            let _ = catalog.add(p);
        }
        if let Ok(p) = GameProfile::new(
            "legacy-ug-winui",
            "Utility Gamer WinUI",
            "UtilityGamer.WinUI.exe",
            video,
        ) {
            let _ = catalog.add(p);
        }
        let obs = crate::process::WinProcessProbe.observe(&catalog);
        !obs.instances.is_empty() || !obs.inconclusive_profiles.is_empty()
    }

    #[cfg(not(windows))]
    fn legacy_process_running() -> bool {
        false
    }
}

impl CoexistenceGuard for WinCoexistenceGuard {
    fn check(&self) -> CoexistenceState {
        if Self::legacy_migration_pending() {
            return CoexistenceState::LegacyJournalPending;
        }
        if Self::legacy_process_running() {
            return CoexistenceState::LegacyRunning;
        }
        CoexistenceState::Clear
    }
}
