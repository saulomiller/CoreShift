//! Catálogo de ajustes do Windows. A ordem dos destinos define a ordem dos valores no backup.
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TweakCategory {
    GamesAndInput,
    Appearance,
    Background,
    Suggestions,
    Privacy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hive {
    Hkcu,
    Hklm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetKind {
    RegDword {
        hive: Hive,
        path: &'static str,
        name: &'static str,
        on: u32,
        off: u32,
    },
    RegString {
        hive: Hive,
        path: &'static str,
        name: &'static str,
        on: &'static str,
        off: &'static str,
    },
    RegCompositeDirectX {
        hive: Hive,
        path: &'static str,
        name: &'static str,
    },
    RegCompositeSettingsHome {
        hive: Hive,
        path: &'static str,
        name: &'static str,
    },
    Spi {
        get_action: u32,
        set_action: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingDefault {
    Unknown,
    On,
    Off,
    OnSinceBuild(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TweakSpec {
    pub id: &'static str,
    pub category: TweakCategory,
    pub requires_pro_plus: bool,
    pub min_build: Option<u32>,
    pub missing_default: MissingDefault,
    pub targets: &'static [TargetKind],
}

/// Atalhos de acessibilidade separados (corrige o bug do legado que alterava os três juntos).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccessibilityShortcut {
    StickyKeys,
    ToggleKeys,
    FilterKeys,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObservedState {
    On,
    Off,
    Unknown,
    ReadError(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegValue {
    Dword(u32),
    Text(String),
    Bool(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TweakError {
    Io(String),
    PolicyManaged,
    RequiresProPlus,
    UnsupportedBuild,
    PartialWrite {
        succeeded: usize,
        total: usize,
        reason: String,
    },
}

pub trait SystemStore {
    fn read(&self, target: &TargetKind) -> Result<Option<RegValue>, TweakError>;
    fn write(&mut self, target: &TargetKind, value: Option<&RegValue>) -> Result<(), TweakError>;
}

/// Catálogo completo com as 27 opções documentadas em `sistema.md` (25 de Registro com 32 destinos + 2 SPI).
pub const CATALOG: &[TweakSpec] = &[
    // --- Jogos e entrada (3) ---
    TweakSpec {
        id: "GameMode",
        category: TweakCategory::GamesAndInput,
        requires_pro_plus: false,
        min_build: None,
        missing_default: MissingDefault::OnSinceBuild(22000),
        targets: &[TargetKind::RegDword {
            hive: Hive::Hkcu,
            path: r"SOFTWARE\Microsoft\GameBar",
            name: "AutoGameModeEnabled",
            on: 1,
            off: 0,
        }],
    },
    TweakSpec {
        id: "WindowedOptimizations",
        category: TweakCategory::GamesAndInput,
        requires_pro_plus: false,
        min_build: Some(22621),
        missing_default: MissingDefault::Unknown,
        targets: &[TargetKind::RegCompositeDirectX {
            hive: Hive::Hkcu,
            path: r"SOFTWARE\Microsoft\DirectX\UserGpuPreferences",
            name: "DirectXUserGlobalSettings",
        }],
    },
    TweakSpec {
        id: "BackgroundRecording",
        category: TweakCategory::GamesAndInput,
        requires_pro_plus: false,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[TargetKind::RegDword {
            hive: Hive::Hkcu,
            path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\GameDVR",
            name: "HistoricalCaptureEnabled",
            on: 1,
            off: 0,
        }],
    },
    // --- Aparência (3) ---
    TweakSpec {
        id: "VisualEffects",
        category: TweakCategory::Appearance,
        requires_pro_plus: false,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[TargetKind::Spi {
            get_action: 0x103E,
            set_action: 0x103F,
        }],
    },
    TweakSpec {
        id: "Transparency",
        category: TweakCategory::Appearance,
        requires_pro_plus: false,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[TargetKind::RegDword {
            hive: Hive::Hkcu,
            path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            name: "EnableTransparency",
            on: 1,
            off: 0,
        }],
    },
    TweakSpec {
        id: "ClientAreaAnimations",
        category: TweakCategory::Appearance,
        requires_pro_plus: false,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[TargetKind::Spi {
            get_action: 0x1042,
            set_action: 0x1043,
        }],
    },
    // --- Segundo plano (1) ---
    TweakSpec {
        id: "BackgroundApps",
        category: TweakCategory::Background,
        requires_pro_plus: true,
        min_build: None,
        missing_default: MissingDefault::On,
        targets: &[TargetKind::RegDword {
            hive: Hive::Hklm,
            path: r"SOFTWARE\Policies\Microsoft\Windows\AppPrivacy",
            name: "LetAppsRunInBackground",
            on: 0,
            off: 2,
        }],
    },
    // --- Sugestões do Windows (9) ---
    TweakSpec {
        id: "PersonalizedOffers",
        category: TweakCategory::Suggestions,
        requires_pro_plus: false,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[TargetKind::RegDword {
            hive: Hive::Hkcu,
            path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\Privacy",
            name: "TailoredExperiencesWithDiagnosticDataEnabled",
            on: 1,
            off: 0,
        }],
    },
    TweakSpec {
        id: "AdvertisingId",
        category: TweakCategory::Suggestions,
        requires_pro_plus: false,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[TargetKind::RegDword {
            hive: Hive::Hkcu,
            path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\AdvertisingInfo",
            name: "Enabled",
            on: 1,
            off: 0,
        }],
    },
    TweakSpec {
        id: "SuggestedContent",
        category: TweakCategory::Suggestions,
        requires_pro_plus: false,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[
            TargetKind::RegDword {
                hive: Hive::Hkcu,
                path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\ContentDeliveryManager",
                name: "SubscribedContent-338393Enabled",
                on: 1,
                off: 0,
            },
            TargetKind::RegDword {
                hive: Hive::Hkcu,
                path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\ContentDeliveryManager",
                name: "SubscribedContent-353694Enabled",
                on: 1,
                off: 0,
            },
            TargetKind::RegDword {
                hive: Hive::Hkcu,
                path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\ContentDeliveryManager",
                name: "SubscribedContent-353696Enabled",
                on: 1,
                off: 0,
            },
        ],
    },
    TweakSpec {
        id: "SettingsHome",
        category: TweakCategory::Suggestions,
        requires_pro_plus: true,
        min_build: None,
        missing_default: MissingDefault::On,
        targets: &[TargetKind::RegCompositeSettingsHome {
            hive: Hive::Hklm,
            path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer",
            name: "SettingsPageVisibility",
        }],
    },
    TweakSpec {
        id: "SuggestedNotifications",
        category: TweakCategory::Suggestions,
        requires_pro_plus: false,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[TargetKind::RegDword {
            hive: Hive::Hkcu,
            path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\Notifications\Settings\Windows.SystemToast.Suggested",
            name: "Enabled",
            on: 1,
            off: 0,
        }],
    },
    TweakSpec {
        id: "LockScreenTips",
        category: TweakCategory::Suggestions,
        requires_pro_plus: false,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[
            TargetKind::RegDword {
                hive: Hive::Hkcu,
                path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\ContentDeliveryManager",
                name: "SubscribedContent-338387Enabled",
                on: 1,
                off: 0,
            },
            TargetKind::RegDword {
                hive: Hive::Hkcu,
                path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\ContentDeliveryManager",
                name: "RotatingLockScreenOverlayEnabled",
                on: 1,
                off: 0,
            },
        ],
    },
    TweakSpec {
        id: "WindowsTips",
        category: TweakCategory::Suggestions,
        requires_pro_plus: false,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[TargetKind::RegDword {
            hive: Hive::Hkcu,
            path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\ContentDeliveryManager",
            name: "SubscribedContent-338389Enabled",
            on: 1,
            off: 0,
        }],
    },
    TweakSpec {
        id: "WelcomeExperience",
        category: TweakCategory::Suggestions,
        requires_pro_plus: false,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[TargetKind::RegDword {
            hive: Hive::Hkcu,
            path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\ContentDeliveryManager",
            name: "SubscribedContent-310093Enabled",
            on: 1,
            off: 0,
        }],
    },
    TweakSpec {
        id: "DeviceSetup",
        category: TweakCategory::Suggestions,
        requires_pro_plus: false,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[TargetKind::RegDword {
            hive: Hive::Hkcu,
            path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\UserProfileEngagement",
            name: "ScoobeSystemSettingEnabled",
            on: 1,
            off: 0,
        }],
    },
    // --- Privacidade (11) ---
    TweakSpec {
        id: "Location",
        category: TweakCategory::Privacy,
        requires_pro_plus: false,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[TargetKind::RegString {
            hive: Hive::Hklm,
            path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location",
            name: "Value",
            on: "Allow",
            off: "Deny",
        }],
    },
    TweakSpec {
        id: "OptionalDiagnosticData",
        category: TweakCategory::Privacy,
        requires_pro_plus: true,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[TargetKind::RegDword {
            hive: Hive::Hklm,
            path: r"SOFTWARE\Policies\Microsoft\Windows\DataCollection",
            name: "AllowTelemetry",
            on: 3,
            off: 1,
        }],
    },
    TweakSpec {
        id: "Ceip",
        category: TweakCategory::Privacy,
        requires_pro_plus: true,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[TargetKind::RegDword {
            hive: Hive::Hklm,
            path: r"SOFTWARE\Policies\Microsoft\SQMClient\Windows",
            name: "CEIPEnable",
            on: 1,
            off: 0,
        }],
    },
    TweakSpec {
        id: "ApplicationTelemetry",
        category: TweakCategory::Privacy,
        requires_pro_plus: true,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[TargetKind::RegDword {
            hive: Hive::Hklm,
            path: r"SOFTWARE\Policies\Microsoft\Windows\AppCompat",
            name: "AITEnable",
            on: 1,
            off: 0,
        }],
    },
    TweakSpec {
        id: "LaunchTracking",
        category: TweakCategory::Privacy,
        requires_pro_plus: false,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[TargetKind::RegDword {
            hive: Hive::Hkcu,
            path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
            name: "Start_TrackProgs",
            on: 1,
            off: 0,
        }],
    },
    TweakSpec {
        id: "ImproveTyping",
        category: TweakCategory::Privacy,
        requires_pro_plus: false,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[TargetKind::RegDword {
            hive: Hive::Hkcu,
            path: r"SOFTWARE\Microsoft\Input\TIPC",
            name: "Enabled",
            on: 1,
            off: 0,
        }],
    },
    TweakSpec {
        id: "PersonalizeTyping",
        category: TweakCategory::Privacy,
        requires_pro_plus: false,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[
            TargetKind::RegDword {
                hive: Hive::Hkcu,
                path: r"SOFTWARE\Microsoft\InputPersonalization",
                name: "RestrictImplicitInkCollection",
                on: 0,
                off: 1,
            },
            TargetKind::RegDword {
                hive: Hive::Hkcu,
                path: r"SOFTWARE\Microsoft\InputPersonalization",
                name: "RestrictImplicitTextCollection",
                on: 0,
                off: 1,
            },
            TargetKind::RegDword {
                hive: Hive::Hkcu,
                path: r"SOFTWARE\Microsoft\InputPersonalization\TrainedDataStore",
                name: "HarvestContacts",
                on: 1,
                off: 0,
            },
            TargetKind::RegDword {
                hive: Hive::Hkcu,
                path: r"SOFTWARE\Microsoft\Personalization\Settings",
                name: "AcceptedPrivacyPolicy",
                on: 1,
                off: 0,
            },
            TargetKind::RegDword {
                hive: Hive::Hkcu,
                path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\CPSS\Store\InkingAndTypingPersonalization",
                name: "Value",
                on: 1,
                off: 0,
            },
        ],
    },
    TweakSpec {
        id: "ErrorReporting",
        category: TweakCategory::Privacy,
        requires_pro_plus: false,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[TargetKind::RegDword {
            hive: Hive::Hklm,
            path: r"SOFTWARE\Microsoft\Windows\Windows Error Reporting",
            name: "Disabled",
            on: 0,
            off: 1,
        }],
    },
    TweakSpec {
        id: "LockScreenCamera",
        category: TweakCategory::Privacy,
        requires_pro_plus: true,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[TargetKind::RegDword {
            hive: Hive::Hklm,
            path: r"SOFTWARE\Policies\Microsoft\Windows\Personalization",
            name: "NoLockScreenCamera",
            on: 0,
            off: 1,
        }],
    },
    TweakSpec {
        id: "CameraIndicator",
        category: TweakCategory::Privacy,
        requires_pro_plus: false,
        min_build: None,
        missing_default: MissingDefault::Off,
        targets: &[TargetKind::RegDword {
            hive: Hive::Hklm,
            path: r"SOFTWARE\Microsoft\OEM\Device\Capture",
            name: "NoPhysicalCameraLED",
            on: 1,
            off: 0,
        }],
    },
    TweakSpec {
        id: "OnlineSpeech",
        category: TweakCategory::Privacy,
        requires_pro_plus: false,
        min_build: None,
        missing_default: MissingDefault::Unknown,
        targets: &[TargetKind::RegDword {
            hive: Hive::Hkcu,
            path: r"SOFTWARE\Microsoft\Speech_OneCore\Settings\OnlineSpeechPrivacy",
            name: "HasAccepted",
            on: 1,
            off: 0,
        }],
    },
];

pub fn find_spec(id: &str) -> Option<&'static TweakSpec> {
    CATALOG.iter().find(|s| s.id == id)
}

/// Atualiza `SwapEffectUpgradeEnable` preservando todos os demais campos de `DirectXUserGlobalSettings`.
pub fn update_directx_swap_effect(existing: Option<&str>, desired: Option<bool>) -> Option<String> {
    let mut pairs: Vec<(&str, &str)> = Vec::new();
    if let Some(raw) = existing {
        for part in raw.split(';').filter(|p| !p.trim().is_empty()) {
            if let Some((k, v)) = part.split_once('=')
                && !k.trim().eq_ignore_ascii_case("SwapEffectUpgradeEnable")
            {
                pairs.push((k.trim(), v.trim()));
            }
        }
    }
    if let Some(on) = desired {
        pairs.push(("SwapEffectUpgradeEnable", if on { "1" } else { "0" }));
    }
    if pairs.is_empty() {
        return None;
    }
    let mut out = String::new();
    for (k, v) in pairs {
        out.push_str(k);
        out.push('=');
        out.push_str(v);
        out.push(';');
    }
    Some(out)
}

pub fn read_directx_swap_effect(raw: Option<&str>) -> ObservedState {
    let Some(raw) = raw else {
        return ObservedState::Unknown;
    };
    for part in raw.split(';').filter(|p| !p.trim().is_empty()) {
        if let Some((k, v)) = part.split_once('=')
            && k.trim().eq_ignore_ascii_case("SwapEffectUpgradeEnable")
        {
            return match v.trim() {
                "1" => ObservedState::On,
                "0" => ObservedState::Off,
                _ => ObservedState::Unknown,
            };
        }
    }
    ObservedState::Unknown
}

/// Atualiza a visibilidade de `home` em `SettingsPageVisibility` preservando demais páginas.
pub fn update_settings_home_visibility(existing: Option<&str>, show_home: bool) -> Option<String> {
    let raw = existing.unwrap_or("").trim();
    if raw.is_empty() {
        return if show_home {
            None
        } else {
            Some("hide:home".into())
        };
    }
    if let Some(rest) = raw
        .strip_prefix("hide:")
        .or_else(|| raw.strip_prefix("HIDE:"))
    {
        let mut pages: Vec<&str> = rest
            .split(';')
            .map(str::trim)
            .filter(|p| !p.is_empty() && !p.eq_ignore_ascii_case("home"))
            .collect();
        if !show_home {
            pages.push("home");
        }
        if pages.is_empty() {
            None
        } else {
            Some(format!("hide:{}", pages.join(";")))
        }
    } else {
        Some(raw.to_string())
    }
}

#[derive(Debug, Default)]
pub struct TweaksCoordinator {
    /// Guarda o primeiro valor observado por destino (na ordem do catálogo) antes de qualquer escrita.
    backups: HashMap<&'static str, Vec<Option<RegValue>>>,
}

impl TweaksCoordinator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn has_backup(&self, id: &str) -> bool {
        self.backups.contains_key(id)
    }

    pub fn read_state(
        &self,
        spec: &TweakSpec,
        build: u32,
        store: &dyn SystemStore,
    ) -> ObservedState {
        let mut states = Vec::with_capacity(spec.targets.len());
        for target in spec.targets {
            match store.read(target) {
                Err(err) => return ObservedState::ReadError(format!("{err:?}")),
                Ok(None) => {
                    let s = match spec.missing_default {
                        MissingDefault::Unknown => ObservedState::Unknown,
                        MissingDefault::On => ObservedState::On,
                        MissingDefault::Off => ObservedState::Off,
                        MissingDefault::OnSinceBuild(min) => {
                            if build >= min {
                                ObservedState::On
                            } else {
                                ObservedState::Unknown
                            }
                        }
                    };
                    states.push(s);
                }
                Ok(Some(val)) => {
                    let s = match (target, &val) {
                        (TargetKind::RegDword { on, off, .. }, RegValue::Dword(v)) => {
                            if v == on {
                                ObservedState::On
                            } else if v == off {
                                ObservedState::Off
                            } else {
                                ObservedState::Unknown
                            }
                        }
                        (TargetKind::RegString { on, off, .. }, RegValue::Text(v)) => {
                            if v.eq_ignore_ascii_case(on) {
                                ObservedState::On
                            } else if v.eq_ignore_ascii_case(off) {
                                ObservedState::Off
                            } else {
                                ObservedState::Unknown
                            }
                        }
                        (TargetKind::RegCompositeDirectX { .. }, RegValue::Text(v)) => {
                            read_directx_swap_effect(Some(v))
                        }
                        (TargetKind::RegCompositeSettingsHome { .. }, RegValue::Text(v)) => {
                            if v.to_ascii_lowercase().contains("home")
                                && v.to_ascii_lowercase().starts_with("hide:")
                            {
                                ObservedState::Off
                            } else {
                                ObservedState::On
                            }
                        }
                        (TargetKind::Spi { .. }, RegValue::Bool(b)) => {
                            if *b {
                                ObservedState::On
                            } else {
                                ObservedState::Off
                            }
                        }
                        _ => ObservedState::Unknown,
                    };
                    states.push(s);
                }
            }
        }
        if states.iter().all(|s| *s == ObservedState::On) {
            ObservedState::On
        } else if states.iter().all(|s| *s == ObservedState::Off) {
            ObservedState::Off
        } else {
            ObservedState::Unknown
        }
    }

    pub fn apply(
        &mut self,
        spec: &'static TweakSpec,
        enable: bool,
        build: u32,
        is_pro_plus: bool,
        store: &mut dyn SystemStore,
    ) -> Result<(), TweakError> {
        if spec.requires_pro_plus && !is_pro_plus {
            return Err(TweakError::RequiresProPlus);
        }
        if let Some(min) = spec.min_build
            && build < min
        {
            return Err(TweakError::UnsupportedBuild);
        }

        let mut originals = Vec::with_capacity(spec.targets.len());
        for target in spec.targets {
            originals.push(store.read(target)?);
        }
        self.backups.entry(spec.id).or_insert(originals.clone());

        for (idx, target) in spec.targets.iter().enumerate() {
            let next_val = match target {
                TargetKind::RegDword { on, off, .. } => {
                    Some(RegValue::Dword(if enable { *on } else { *off }))
                }
                TargetKind::RegString { on, off, .. } => Some(RegValue::Text(
                    (if enable { *on } else { *off }).to_string(),
                )),
                TargetKind::RegCompositeDirectX { .. } => {
                    let existing = match store.read(target)? {
                        Some(RegValue::Text(s)) => Some(s),
                        _ => None,
                    };
                    update_directx_swap_effect(existing.as_deref(), Some(enable))
                        .map(RegValue::Text)
                }
                TargetKind::RegCompositeSettingsHome { .. } => {
                    let existing = match store.read(target)? {
                        Some(RegValue::Text(s)) => Some(s),
                        _ => None,
                    };
                    update_settings_home_visibility(existing.as_deref(), enable)
                        .map(RegValue::Text)
                }
                TargetKind::Spi { .. } => Some(RegValue::Bool(enable)),
            };
            if let Err(err) = store.write(target, next_val.as_ref()) {
                return Err(TweakError::PartialWrite {
                    succeeded: idx,
                    total: spec.targets.len(),
                    reason: format!("{err:?}"),
                });
            }
        }
        Ok(())
    }

    /// Restaura o backup preservando edições de terceiros em strings compostas (DirectX / SettingsHome).
    pub fn restore(
        &mut self,
        spec: &'static TweakSpec,
        store: &mut dyn SystemStore,
    ) -> Result<(), TweakError> {
        let Some(originals) = self.backups.get(spec.id).cloned() else {
            return Ok(());
        };
        for (idx, (target, orig)) in spec.targets.iter().zip(originals.iter()).enumerate() {
            let to_write = match target {
                TargetKind::RegCompositeDirectX { .. } => {
                    let orig_field = match orig {
                        Some(RegValue::Text(s)) => match read_directx_swap_effect(Some(s)) {
                            ObservedState::On => Some(true),
                            ObservedState::Off => Some(false),
                            _ => None,
                        },
                        _ => None,
                    };
                    let live = match store.read(target)? {
                        Some(RegValue::Text(s)) => Some(s),
                        _ => None,
                    };
                    update_directx_swap_effect(live.as_deref(), orig_field).map(RegValue::Text)
                }
                TargetKind::RegCompositeSettingsHome { .. } => {
                    let orig_show = match orig {
                        Some(RegValue::Text(s)) => !(s.to_ascii_lowercase().starts_with("hide:")
                            && s.to_ascii_lowercase().contains("home")),
                        _ => true,
                    };
                    let live = match store.read(target)? {
                        Some(RegValue::Text(s)) => Some(s),
                        _ => None,
                    };
                    update_settings_home_visibility(live.as_deref(), orig_show).map(RegValue::Text)
                }
                _ => orig.clone(),
            };
            if let Err(err) = store.write(target, to_write.as_ref()) {
                return Err(TweakError::PartialWrite {
                    succeeded: idx,
                    total: spec.targets.len(),
                    reason: format!("{err:?}"),
                });
            }
        }
        self.backups.remove(spec.id);
        Ok(())
    }
}
