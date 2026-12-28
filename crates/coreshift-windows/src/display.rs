//! Adaptador nativo de vídeo (EnumDisplayDevicesW / EnumDisplaySettingsExW / ChangeDisplaySettingsExW).
//! Altera apenas o modo ativo (flags = 0), nunca escreve no modo persistente de logon.
//! Faz cache do catálogo de modos suportados para não varrer centenas de modos no driver a cada segundo.
use coreshift_core::{
    profiles::{DisplayMode, MonitorId, ScalingMode},
    sessions::{DisplayAdapter, DisplayError, DisplaySnapshot},
};

/// Normaliza nomes genéricos de monitor (PnP genérico, padrão) para string vazia,
/// permitindo que a interface use um rótulo posicional amigável ("Monitor 2").
pub fn clean_monitor_friendly_name(raw: &str) -> String {
    const GENERIC: &[&str] = &[
        "generic pnp monitor",
        "monitor pnp genérico",
        "monitor genérico pnp",
        "generic non-pnp monitor",
        "monitor não pnp genérico",
        "default monitor",
        "monitor padrão",
    ];
    let trimmed = raw.trim().trim_matches('\0').trim();
    let lower = trimmed.to_lowercase();
    if trimmed.is_empty() || GENERIC.contains(&lower.as_str()) {
        String::new()
    } else {
        trimmed.to_string()
    }
}

/// Sufixo numérico de `\\.\DISPLAY<N>` para ordenação natural (DISPLAY2 antes de DISPLAY10).
pub fn display_number(device_name: &str) -> u32 {
    let digits: String = device_name
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    digits.parse().unwrap_or(u32::MAX)
}

/// Ordena monitores com o principal sempre primeiro, depois DISPLAY<N> crescente.
pub fn sort_monitors(list: &mut [coreshift_core::profiles::MonitorInfo]) {
    list.sort_by(|a, b| {
        b.is_primary
            .cmp(&a.is_primary)
            .then_with(|| display_number(a.id.as_str()).cmp(&display_number(b.id.as_str())))
            .then_with(|| a.id.as_str().cmp(b.id.as_str()))
    });
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::wide;
    use coreshift_core::profiles::MonitorInfo;
    use std::{
        collections::{BTreeSet, HashMap},
        ptr::null,
        sync::{Mutex, OnceLock},
    };

    pub const ENUM_CURRENT_SETTINGS: u32 = u32::MAX; // -1
    pub const ENUM_REGISTRY_SETTINGS: u32 = u32::MAX - 1; // -2
    const EDS_RAWMODE: u32 = 0x0000_0002;
    const CDS_UPDATEREGISTRY: u32 = 0x0000_0001;
    const CDS_TEST: u32 = 0x0000_0002;
    const DISP_CHANGE_SUCCESSFUL: i32 = 0;

    const DM_BITSPERPEL: u32 = 0x0004_0000;
    const DM_PELSWIDTH: u32 = 0x0008_0000;
    const DM_PELSHEIGHT: u32 = 0x0010_0000;
    const DM_DISPLAYFREQUENCY: u32 = 0x0040_0000;
    pub(crate) const DM_DISPLAYFIXEDOUTPUT: u32 = 0x2000_0000;

    pub(crate) const DMDFO_DEFAULT: u32 = 0;
    pub(crate) const DMDFO_STRETCH: u32 = 1;
    pub(crate) const DMDFO_CENTER: u32 = 2;

    const DISPLAY_DEVICE_ATTACHED_TO_DESKTOP: u32 = 0x0000_0001;
    const DISPLAY_DEVICE_PRIMARY_DEVICE: u32 = 0x0000_0004;

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct DevModeW {
        pub dm_device_name: [u16; 32],
        pub dm_spec_version: u16,
        pub dm_driver_version: u16,
        pub dm_size: u16,
        pub dm_driver_extra: u16,
        pub dm_fields: u32,
        pub dm_position_x: i32,
        pub dm_position_y: i32,
        pub dm_display_orientation: u32,
        pub dm_display_fixed_output: u32,
        pub dm_color: i16,
        pub dm_duplex: i16,
        pub dm_y_resolution: i16,
        pub dm_tt_option: i16,
        pub dm_collate: i16,
        pub dm_form_name: [u16; 32],
        pub dm_log_pixels: u16,
        pub dm_bits_per_pel: u32,
        pub dm_pels_width: u32,
        pub dm_pels_height: u32,
        pub dm_display_flags: u32,
        pub dm_display_frequency: u32,
        pub dm_icm_method: u32,
        pub dm_icm_intent: u32,
        pub dm_media_type: u32,
        pub dm_dither_type: u32,
        pub dm_reserved1: u32,
        pub dm_reserved2: u32,
        pub dm_panning_width: u32,
        pub dm_panning_height: u32,
    }

    impl DevModeW {
        pub fn zeroed() -> Self {
            let mut dm: Self = unsafe { std::mem::zeroed() };
            dm.dm_size = std::mem::size_of::<Self>() as u16;
            dm
        }
    }

    /// `DISPLAY_DEVICEW` (840 bytes).
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct DisplayDeviceW {
        pub cb: u32,
        pub device_name: [u16; 32],
        pub device_string: [u16; 128],
        pub state_flags: u32,
        pub device_id: [u16; 128],
        pub device_key: [u16; 128],
    }

    impl DisplayDeviceW {
        pub fn zeroed() -> Self {
            let mut dd: Self = unsafe { std::mem::zeroed() };
            dd.cb = std::mem::size_of::<Self>() as u32;
            dd
        }
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumDisplayDevicesW(
            lp_device: *const u16,
            i_dev_num: u32,
            lp_display_device: *mut DisplayDeviceW,
            dw_flags: u32,
        ) -> i32;
        fn EnumDisplaySettingsExW(
            lpsz_device_name: *const u16,
            i_mode_num: u32,
            lp_dev_mode: *mut DevModeW,
            dw_flags: u32,
        ) -> i32;
        fn ChangeDisplaySettingsExW(
            lpsz_device_name: *const u16,
            lp_dev_mode: *const DevModeW,
            hwnd: isize,
            dw_flags: u32,
            lparam: *const std::ffi::c_void,
        ) -> i32;
    }

    fn utf16_z_to_string(buf: &[u16]) -> String {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..end])
    }

    fn device_ptr(monitor: &MonitorId) -> Option<Vec<u16>> {
        let name = monitor.as_str();
        if name.is_empty() || name.eq_ignore_ascii_case("PRIMARY") {
            None
        } else {
            Some(wide(name))
        }
    }

    static MODE_CACHE: OnceLock<Mutex<HashMap<String, Vec<DisplayMode>>>> = OnceLock::new();

    fn cached_supported_modes(monitor: &MonitorId, ptr: *const u16) -> Vec<DisplayMode> {
        let cache = MODE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(guard) = cache.lock()
            && let Some(existing) = guard.get(monitor.as_str())
        {
            return existing.clone();
        }
        let mut modes = BTreeSet::new();
        let mut idx = 0u32;
        loop {
            let mut dm = DevModeW::zeroed();
            if unsafe { EnumDisplaySettingsExW(ptr, idx, &mut dm, EDS_RAWMODE) } == 0 {
                break;
            }
            if dm.dm_display_frequency >= 30 && dm.dm_pels_width >= 640 && dm.dm_pels_height >= 480
            {
                modes.insert((dm.dm_pels_width, dm.dm_pels_height, dm.dm_display_frequency));
            }
            idx += 1;
        }
        let list: Vec<DisplayMode> = modes
            .into_iter()
            .map(|(w, h, hz)| DisplayMode::new(w, h, hz))
            .collect();
        if !list.is_empty()
            && let Ok(mut guard) = cache.lock()
        {
            guard.insert(monitor.as_str().to_string(), list.clone());
        }
        list
    }

    pub fn invalidate_mode_cache() {
        if let Some(cache) = MODE_CACHE.get()
            && let Ok(mut guard) = cache.lock()
        {
            guard.clear();
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum CandidateKind {
        ExactRawScaling,
        InjectedScaling,
        DriverOrDisplayDefault,
    }

    fn sanitize(mut dm: DevModeW, current: Option<&DevModeW>) -> DevModeW {
        dm.dm_size = std::mem::size_of::<DevModeW>() as u16;
        // Bytes privados do driver não cabem neste DEVMODEW na pilha: nunca anunciá-los.
        dm.dm_driver_extra = 0;
        if let Some(cur) = current {
            dm.dm_position_x = cur.dm_position_x;
            dm.dm_position_y = cur.dm_position_y;
        }
        dm
    }

    fn synthesize(mode: DisplayMode, preferred_bpp: u32, current: Option<&DevModeW>) -> DevModeW {
        let mut dm = current.copied().unwrap_or_else(DevModeW::zeroed);
        dm.dm_fields |= DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY | DM_BITSPERPEL;
        dm.dm_bits_per_pel = preferred_bpp;
        dm.dm_pels_width = mode.width;
        dm.dm_pels_height = mode.height;
        dm.dm_display_frequency = mode.hz;
        dm
    }

    fn cleared(mut dm: DevModeW) -> DevModeW {
        dm.dm_fields &= !DM_DISPLAYFIXEDOUTPUT;
        dm.dm_display_fixed_output = DMDFO_DEFAULT;
        dm
    }

    /// Gera, em ordem de preferência, os DEVMODEW a testar para `mode` com a escala pedida.
    /// Sempre termina com um candidato sem `DM_DISPLAYFIXEDOUTPUT` (escala delegada ao driver/monitor).
    pub(crate) fn build_mode_candidates(
        mode: DisplayMode,
        scaling: ScalingMode,
        preferred_bpp: u32,
        current: Option<DevModeW>,
        raw_modes: &[DevModeW],
    ) -> Vec<(CandidateKind, DevModeW)> {
        let cur = current.as_ref();
        let same_mode = |d: &&DevModeW| {
            d.dm_pels_width == mode.width
                && d.dm_pels_height == mode.height
                && d.dm_display_frequency == mode.hz
        };
        // Preferência pelo bpp atual; aceita qualquer bpp >= 24 (ex.: 10-bit/HDR).
        let mut matches: Vec<&DevModeW> = raw_modes
            .iter()
            .filter(same_mode)
            .filter(|d| d.dm_bits_per_pel == preferred_bpp)
            .collect();
        matches.extend(
            raw_modes
                .iter()
                .filter(same_mode)
                .filter(|d| d.dm_bits_per_pel != preferred_bpp && d.dm_bits_per_pel >= 24),
        );
        let any_match = matches.first().copied().copied();
        let default_fixed_match = matches
            .iter()
            .find(|d| d.dm_display_fixed_output == DMDFO_DEFAULT)
            .copied()
            .copied();
        let base = default_fixed_match
            .or(any_match)
            .unwrap_or_else(|| synthesize(mode, preferred_bpp, cur));

        let mut out = Vec::new();
        let desired_fixed_out = match scaling {
            ScalingMode::DriverDefault => DMDFO_DEFAULT,
            ScalingMode::Stretched => DMDFO_STRETCH,
            ScalingMode::Centered => DMDFO_CENTER,
        };
        if desired_fixed_out == DMDFO_DEFAULT {
            // Modo bruto do driver que já declara DMDFO_DEFAULT explicitamente (comportamento anterior).
            if let Some(exact) = default_fixed_match
                && exact.dm_fields & DM_DISPLAYFIXEDOUTPUT != 0
            {
                out.push((CandidateKind::ExactRawScaling, sanitize(exact, cur)));
            }
        } else if let Some(exact) = matches
            .iter()
            .find(|d| d.dm_display_fixed_output == desired_fixed_out)
        {
            let mut dm = **exact;
            dm.dm_fields |= DM_DISPLAYFIXEDOUTPUT;
            out.push((CandidateKind::ExactRawScaling, sanitize(dm, cur)));
        }
        if desired_fixed_out != DMDFO_DEFAULT {
            let mut injected = base;
            injected.dm_fields |= DM_DISPLAYFIXEDOUTPUT;
            injected.dm_display_fixed_output = desired_fixed_out;
            // Se não houver base padrão, a injeção sobre a variante exata seria idêntica.
            if out.is_empty() || default_fixed_match.is_some() {
                out.push((CandidateKind::InjectedScaling, sanitize(injected, cur)));
            }
        }
        out.push((
            CandidateKind::DriverOrDisplayDefault,
            sanitize(cleared(base), cur),
        ));
        out
    }

    #[derive(Debug, Default)]
    pub struct WinDisplayAdapter;

    impl WinDisplayAdapter {
        pub fn read_active_mode_fast(
            &self,
            monitor: &MonitorId,
        ) -> Result<DisplayMode, DisplayError> {
            let dev = device_ptr(monitor);
            let ptr = dev.as_ref().map_or(null(), |v| v.as_ptr());
            let mut cur = DevModeW::zeroed();
            if unsafe { EnumDisplaySettingsExW(ptr, ENUM_CURRENT_SETTINGS, &mut cur, 0) } == 0 {
                return Err(DisplayError::Unavailable);
            }
            Ok(DisplayMode::new(
                cur.dm_pels_width,
                cur.dm_pels_height,
                cur.dm_display_frequency,
            ))
        }

        pub fn read_persistent_mode(
            &self,
            monitor: &MonitorId,
        ) -> Result<DisplayMode, DisplayError> {
            let dev = device_ptr(monitor).or_else(|| {
                Self::attached_adapters()
                    .into_iter()
                    .find(|a| a.state_flags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0)
                    .map(|a| a.device_name.to_vec())
            });
            let ptr = dev.as_ref().map_or(null(), |v| v.as_ptr());
            let mut dm = DevModeW::zeroed();
            let ok = unsafe { EnumDisplaySettingsExW(ptr, ENUM_REGISTRY_SETTINGS, &mut dm, 0) };
            if ok == 0 {
                return Err(DisplayError::Unavailable);
            }
            Ok(DisplayMode::new(
                dm.dm_pels_width,
                dm.dm_pels_height,
                dm.dm_display_frequency,
            ))
        }

        fn attached_adapters() -> Vec<DisplayDeviceW> {
            let mut out = Vec::new();
            for dev_idx in 0..64u32 {
                let mut adapter = DisplayDeviceW::zeroed();
                if unsafe { EnumDisplayDevicesW(null(), dev_idx, &mut adapter, 0) } == 0 {
                    break;
                }
                if adapter.state_flags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP != 0 {
                    out.push(adapter);
                }
            }
            out
        }

        /// Assinatura leve (sem EDS_RAWMODE) da topologia conectada, para detectar hotplug quando ocioso.
        pub fn attached_topology_signature(&self) -> Vec<(String, bool)> {
            let mut sig: Vec<(String, bool)> = Self::attached_adapters()
                .iter()
                .map(|a| {
                    (
                        utf16_z_to_string(&a.device_name),
                        a.state_flags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0,
                    )
                })
                .collect();
            sig.sort();
            sig
        }

        /// Enumera os monitores ativos com nome GDI real, nome amigável, principal, modos ativo/persistente/suportados.
        pub fn enumerate_monitors(&self) -> Vec<MonitorInfo> {
            let mut names = crate::names::active_names();
            let mut list = Vec::new();
            for adapter in Self::attached_adapters() {
                let dev_name = utf16_z_to_string(&adapter.device_name);
                if dev_name.is_empty() {
                    continue;
                }
                let is_primary = adapter.state_flags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0;
                let id = MonitorId::new(&dev_name);
                let Ok(snap) = self.read_display(&id) else {
                    continue;
                };
                let persistent_mode = self.read_persistent_mode(&id).ok();

                let mut friendly_raw = String::new();
                for mon_idx in 0..8u32 {
                    let mut mon = DisplayDeviceW::zeroed();
                    if unsafe {
                        EnumDisplayDevicesW(adapter.device_name.as_ptr(), mon_idx, &mut mon, 0)
                    } == 0
                    {
                        break;
                    }
                    let name = utf16_z_to_string(&mon.device_string);
                    if mon.state_flags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP != 0 {
                        friendly_raw = name;
                        break;
                    }
                    if mon_idx == 0 {
                        friendly_raw = name;
                    }
                }

                list.push(MonitorInfo {
                    id,
                    friendly_name: names
                        .remove(&dev_name)
                        .unwrap_or_else(|| clean_monitor_friendly_name(&friendly_raw)),
                    is_primary,
                    active_mode: snap.active_mode,
                    persistent_mode,
                    supported_modes: snap.supported_modes,
                });
            }
            sort_monitors(&mut list);
            if list.is_empty() {
                let id = MonitorId::new("PRIMARY");
                if let Ok(snap) = self.read_display(&id) {
                    list.push(MonitorInfo {
                        persistent_mode: self.read_persistent_mode(&id).ok(),
                        id,
                        friendly_name: String::new(),
                        is_primary: true,
                        active_mode: snap.active_mode,
                        supported_modes: snap.supported_modes,
                    });
                }
            }
            list
        }
    }

    impl DisplayAdapter for WinDisplayAdapter {
        fn read_display(&self, monitor: &MonitorId) -> Result<DisplaySnapshot, DisplayError> {
            let dev = device_ptr(monitor);
            let ptr = dev.as_ref().map_or(null(), |v| v.as_ptr());
            let active_mode = self.read_active_mode_fast(monitor)?;
            let mut supported_modes = cached_supported_modes(monitor, ptr);
            if !supported_modes.contains(&active_mode) {
                supported_modes.push(active_mode);
            }
            Ok(DisplaySnapshot {
                monitor: monitor.clone(),
                active_mode,
                supported_modes,
            })
        }

        fn apply_mode(
            &mut self,
            monitor: &MonitorId,
            mode: DisplayMode,
        ) -> Result<(), DisplayError> {
            // Na restauração do desktop nativo, usa DriverDefault (`fixedOut=0`).
            self.apply_mode_with_scaling(monitor, mode, ScalingMode::DriverDefault)
        }

        fn apply_mode_with_scaling(
            &mut self,
            monitor: &MonitorId,
            mode: DisplayMode,
            scaling: ScalingMode,
        ) -> Result<(), DisplayError> {
            self.apply_mode_internal(monitor, mode, scaling, 0)
        }

        fn read_persistent_mode(&self, monitor: &MonitorId) -> Result<DisplayMode, DisplayError> {
            WinDisplayAdapter::read_persistent_mode(self, monitor)
        }

        fn apply_mode_persistent(
            &mut self,
            monitor: &MonitorId,
            mode: DisplayMode,
            scaling: ScalingMode,
        ) -> Result<(), DisplayError> {
            self.apply_mode_internal(monitor, mode, scaling, CDS_UPDATEREGISTRY)
        }
    }

    impl WinDisplayAdapter {
        fn apply_mode_internal(
            &mut self,
            monitor: &MonitorId,
            mode: DisplayMode,
            scaling: ScalingMode,
            apply_flags: u32,
        ) -> Result<(), DisplayError> {
            let dev = device_ptr(monitor).or_else(|| {
                if apply_flags & CDS_UPDATEREGISTRY != 0 {
                    Self::attached_adapters()
                        .into_iter()
                        .find(|a| a.state_flags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0)
                        .map(|a| a.device_name.to_vec())
                } else {
                    None
                }
            });
            let ptr = dev.as_ref().map_or(null(), |v| v.as_ptr());

            let mut current = DevModeW::zeroed();
            let has_current =
                unsafe { EnumDisplaySettingsExW(ptr, ENUM_CURRENT_SETTINGS, &mut current, 0) } != 0;
            let preferred_bpp = if has_current && current.dm_bits_per_pel > 0 {
                current.dm_bits_per_pel
            } else {
                32
            };

            // Coleta em EDS_RAWMODE apenas os DEVMODEW do mesmo L×A×Hz (todas as variantes de escala/bpp).
            let mut raw_modes = Vec::new();
            let mut idx = 0u32;
            loop {
                let mut cand = DevModeW::zeroed();
                if unsafe { EnumDisplaySettingsExW(ptr, idx, &mut cand, EDS_RAWMODE) } == 0 {
                    break;
                }
                if cand.dm_pels_width == mode.width
                    && cand.dm_pels_height == mode.height
                    && cand.dm_display_frequency == mode.hz
                {
                    raw_modes.push(cand);
                }
                idx += 1;
            }

            let candidates = build_mode_candidates(
                mode,
                scaling,
                preferred_bpp,
                has_current.then_some(current),
                &raw_modes,
            );

            try_candidates(mode, scaling, apply_flags, candidates, |dm, flags| {
                // SAFETY: dev mantém o nome vivo e dm contém uma estrutura de tamanho fixo sem bytes extras.
                unsafe { ChangeDisplaySettingsExW(ptr, dm, 0, flags, null()) }
            })
        }
    }

    fn try_candidates(
        mode: DisplayMode,
        scaling: ScalingMode,
        apply_flags: u32,
        candidates: Vec<(CandidateKind, DevModeW)>,
        mut change: impl FnMut(&DevModeW, u32) -> i32,
    ) -> Result<(), DisplayError> {
        let mut last_apply_err: Option<i32> = None;
        for (kind, dm) in candidates {
            let test = change(&dm, CDS_TEST);
            if test != DISP_CHANGE_SUCCESSFUL {
                continue;
            }
            let res = change(&dm, apply_flags);
            if res == DISP_CHANGE_SUCCESSFUL {
                if scaling != ScalingMode::DriverDefault
                    && kind == CandidateKind::DriverOrDisplayDefault
                {
                    coreshift_core::logging::info(
                        "display",
                        format!(
                            "driver/monitor rejeitou DM_DISPLAYFIXEDOUTPUT para {mode} ({scaling:?}); modo aplicado delegando escala ao monitor/driver"
                        ),
                    );
                }
                return Ok(());
            }
            last_apply_err = Some(res);
        }
        match last_apply_err {
            Some(rc) => Err(DisplayError::ApplyFailed(format!("DISP_CHANGE={rc}"))),
            _ => Err(DisplayError::UnsupportedMode(mode)),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn devmode_uses_native_unicode_display_layout() {
            assert_eq!(std::mem::size_of::<DevModeW>(), 220);
        }

        #[test]
        fn display_device_struct_matches_win32_unicode_abi() {
            assert_eq!(std::mem::size_of::<DisplayDeviceW>(), 840);
        }

        #[test]
        fn reads_live_and_persistent_modes_on_primary_display_readonly() {
            let adapter = WinDisplayAdapter;
            let snap = adapter.read_display(&MonitorId::new("PRIMARY")).unwrap();
            assert!(snap.active_mode.width >= 640);
            assert!(snap.active_mode.height >= 480);
            assert!(snap.active_mode.hz >= 30);
            assert!(!snap.supported_modes.is_empty());
            let persistent = adapter
                .read_persistent_mode(&MonitorId::new("PRIMARY"))
                .unwrap();
            assert!(persistent.width >= 640);
        }

        #[test]
        fn enumerates_live_desktop_monitors_readonly() {
            let adapter = WinDisplayAdapter;
            let monitors = adapter.enumerate_monitors();
            assert!(!monitors.is_empty());
            assert!(monitors[0].is_primary, "principal sempre no índice 0");
            assert_eq!(monitors.iter().filter(|m| m.is_primary).count(), 1);
            for m in &monitors {
                assert!(!m.supported_modes.is_empty());
                assert!(m.supported_modes.contains(&m.active_mode));
                let id = m.id.as_str();
                assert!(id.starts_with(r"\\.\DISPLAY") || id == "PRIMARY", "{id}");
                eprintln!(
                    "monitor detectado: {id} | nome='{}' | principal={} | ativo={} | persistente={:?} | modos={}",
                    m.friendly_name,
                    m.is_primary,
                    m.active_mode,
                    m.persistent_mode,
                    m.supported_modes.len()
                );
            }
            let sig = adapter.attached_topology_signature();
            assert!(!sig.is_empty());
            assert!(sig.iter().any(|(_, primary)| *primary));
        }

        fn raw(w: u32, h: u32, hz: u32, bpp: u32, fixed: u32) -> DevModeW {
            let mut dm = DevModeW::zeroed();
            dm.dm_fields = DM_PELSWIDTH
                | DM_PELSHEIGHT
                | DM_DISPLAYFREQUENCY
                | DM_BITSPERPEL
                | DM_DISPLAYFIXEDOUTPUT;
            dm.dm_pels_width = w;
            dm.dm_pels_height = h;
            dm.dm_display_frequency = hz;
            dm.dm_bits_per_pel = bpp;
            dm.dm_display_fixed_output = fixed;
            dm.dm_driver_extra = 1500;
            dm
        }

        #[test]
        fn scaling_rejected_at_test_or_apply_retries_without_forcing_output() {
            let mode = DisplayMode::new(1920, 1440, 200);
            for reject_at in [CDS_TEST, 0] {
                let mut calls = Vec::new();
                let candidates = build_mode_candidates(mode, ScalingMode::Stretched, 32, None, &[]);
                try_candidates(mode, ScalingMode::Stretched, 0, candidates, |dm, flags| {
                    let forced = dm.dm_fields & DM_DISPLAYFIXEDOUTPUT != 0;
                    calls.push((forced, flags));
                    if forced && flags == reject_at {
                        -2
                    } else {
                        DISP_CHANGE_SUCCESSFUL
                    }
                })
                .unwrap();
                let mut expected = vec![(true, CDS_TEST)];
                if reject_at == 0 {
                    expected.push((true, 0));
                }
                expected.extend([(false, CDS_TEST), (false, 0)]);
                assert_eq!(calls, expected);
            }
        }

        #[test]
        fn mode_candidates_fallback_clears_fixed_output_and_driver_extra() {
            let mode = DisplayMode::new(1440, 1080, 240);
            let mut current = raw(2560, 1440, 240, 32, DMDFO_DEFAULT);
            current.dm_position_x = -2560;
            current.dm_position_y = 120;

            // AMD GPU Scaling Off / CRU: sem variante STRETCH exposta -> injeta e depois limpa.
            let only_default = [raw(1440, 1080, 240, 32, DMDFO_DEFAULT)];
            let c = build_mode_candidates(
                mode,
                ScalingMode::Stretched,
                32,
                Some(current),
                &only_default,
            );
            assert_eq!(c.len(), 2);
            assert_eq!(c[0].0, CandidateKind::InjectedScaling);
            assert_ne!(c[0].1.dm_fields & DM_DISPLAYFIXEDOUTPUT, 0);
            assert_eq!(c[0].1.dm_display_fixed_output, DMDFO_STRETCH);
            assert_eq!(c[1].0, CandidateKind::DriverOrDisplayDefault);
            for (_, dm) in &c {
                assert_eq!(dm.dm_driver_extra, 0);
                assert_eq!(dm.dm_position_x, -2560);
                assert_eq!(dm.dm_position_y, 120);
                assert_eq!(dm.dm_size as usize, std::mem::size_of::<DevModeW>());
                assert_eq!(
                    (dm.dm_pels_width, dm.dm_pels_height, dm.dm_display_frequency),
                    (1440, 1080, 240)
                );
            }
            assert_eq!(c[1].1.dm_fields & DM_DISPLAYFIXEDOUTPUT, 0);
            assert_eq!(c[1].1.dm_display_fixed_output, DMDFO_DEFAULT);

            // Driver expõe STRETCH exato (NVIDIA/Intel típico) -> ExactRaw primeiro, fallback limpo depois.
            let both = [
                raw(1440, 1080, 240, 32, DMDFO_DEFAULT),
                raw(1440, 1080, 240, 32, DMDFO_STRETCH),
            ];
            let c = build_mode_candidates(mode, ScalingMode::Stretched, 32, Some(current), &both);
            assert_eq!(c[0].0, CandidateKind::ExactRawScaling);
            assert_eq!(c[0].1.dm_display_fixed_output, DMDFO_STRETCH);
            assert_eq!(c[1].0, CandidateKind::InjectedScaling);
            assert_eq!(c.last().unwrap().0, CandidateKind::DriverOrDisplayDefault);

            // DriverDefault quando só existe STRETCH: nunca herdar o stretch por acidente.
            let only_stretch = [raw(1440, 1080, 240, 32, DMDFO_STRETCH)];
            let c = build_mode_candidates(
                mode,
                ScalingMode::DriverDefault,
                32,
                Some(current),
                &only_stretch,
            );
            assert_eq!(c.len(), 1);
            assert_eq!(c[0].0, CandidateKind::DriverOrDisplayDefault);
            assert_eq!(c[0].1.dm_fields & DM_DISPLAYFIXEDOUTPUT, 0);
            assert_eq!(c[0].1.dm_display_fixed_output, DMDFO_DEFAULT);
            assert_eq!(c[0].1.dm_driver_extra, 0);

            // HDR/10-bit: modo atual em 30 bpp e driver só lista 32 bpp -> aceita fallback >= 24.
            let c = build_mode_candidates(
                mode,
                ScalingMode::Centered,
                30,
                Some(current),
                &only_default,
            );
            assert_eq!(c[0].0, CandidateKind::InjectedScaling);
            assert_eq!(c[0].1.dm_display_fixed_output, DMDFO_CENTER);
            assert_eq!(c[0].1.dm_bits_per_pel, 32);

            // Sem modo bruto (resolução CRU não listada): sintetiza a partir do atual.
            let c = build_mode_candidates(mode, ScalingMode::Stretched, 32, Some(current), &[]);
            assert_eq!(c.len(), 2);
            assert_eq!(c[1].1.dm_pels_width, 1440);
            assert_eq!(c[1].1.dm_fields & DM_DISPLAYFIXEDOUTPUT, 0);
        }
    }
}

#[cfg(windows)]
pub use imp::{WinDisplayAdapter, invalidate_mode_cache};

#[cfg(test)]
mod pure_tests {
    use super::*;
    use coreshift_core::profiles::MonitorInfo;

    fn info(id: &str, primary: bool) -> MonitorInfo {
        MonitorInfo {
            id: MonitorId::new(id),
            friendly_name: String::new(),
            is_primary: primary,
            active_mode: DisplayMode::new(1920, 1080, 60),
            persistent_mode: None,
            supported_modes: vec![DisplayMode::new(1920, 1080, 60)],
        }
    }

    #[test]
    fn primary_first_then_natural_display_order_and_generic_names_cleared() {
        let mut list = vec![
            info(r"\\.\DISPLAY10", false),
            info(r"\\.\DISPLAY1", false),
            info(r"\\.\DISPLAY2", true),
            info(r"\\.\DISPLAY3", false),
        ];
        sort_monitors(&mut list);
        let ids: Vec<&str> = list.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                r"\\.\DISPLAY2",
                r"\\.\DISPLAY1",
                r"\\.\DISPLAY3",
                r"\\.\DISPLAY10"
            ]
        );
        assert_eq!(clean_monitor_friendly_name("Generic PnP Monitor"), "");
        assert_eq!(clean_monitor_friendly_name("Monitor PnP Genérico"), "");
        assert_eq!(
            clean_monitor_friendly_name("  LG ULTRAGEAR "),
            "LG ULTRAGEAR"
        );
    }
}
