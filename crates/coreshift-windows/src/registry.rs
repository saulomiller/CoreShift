//! Adaptador nativo de Registro (advapi32) e SystemParametersInfoW (user32) para os 27 ajustes.
use coreshift_core::tweaks::{Hive, RegValue, SystemStore, TargetKind, TweakError};

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::wide;
    use std::{ffi::c_void, ptr::null_mut};

    const HKEY_CURRENT_USER: isize = -2147483647; // 0x80000001
    const HKEY_LOCAL_MACHINE: isize = -2147483646; // 0x80000002
    const KEY_READ: u32 = 0x0002_0019;
    const KEY_ENUMERATE_SUB_KEYS: u32 = 0x0008;
    const KEY_SET_VALUE: u32 = 0x0002;
    const REG_SZ: u32 = 1;
    const REG_DWORD: u32 = 4;
    const ERROR_SUCCESS: i32 = 0;
    const ERROR_FILE_NOT_FOUND: i32 = 2;
    const ERROR_NO_MORE_ITEMS: i32 = 259;
    const SPIF_UPDATEINIFILE: u32 = 0x0001;
    const SPIF_SENDCHANGE: u32 = 0x0002;
    const SEE_MASK_NOCLOSEPROCESS: u32 = 0x0000_0040;
    const SW_HIDE: i32 = 0;
    const SW_SHOWNORMAL: i32 = 1;
    const INFINITE: u32 = 0xFFFF_FFFF;

    #[repr(C)]
    struct ShellExecuteInfoW {
        cb_size: u32,
        f_mask: u32,
        hwnd: isize,
        lp_verb: *const u16,
        lp_file: *const u16,
        lp_parameters: *const u16,
        lp_directory: *const u16,
        n_show: i32,
        h_inst_app: isize,
        lp_id_list: *mut c_void,
        lp_class: *const u16,
        hkey_class: isize,
        dw_hot_key: u32,
        h_monitor: isize,
        h_process: isize,
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteExW(p_exec_info: *mut ShellExecuteInfoW) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn WaitForSingleObject(h_handle: isize, dw_milliseconds: u32) -> u32;
        fn CloseHandle(h_object: isize) -> i32;
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(
            hkey: isize,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut isize,
        ) -> i32;
        fn RegEnumKeyExW(
            hkey: isize,
            dw_index: u32,
            lp_name: *mut u16,
            lpcch_name: *mut u32,
            lp_reserved: *mut u32,
            lp_class: *mut u16,
            lpcch_class: *mut u32,
            lpft_last_write_time: *mut c_void,
        ) -> i32;
        fn RegCreateKeyExW(
            hkey: isize,
            lp_sub_key: *const u16,
            reserved: u32,
            lp_class: *const u16,
            dw_options: u32,
            sam_desired: u32,
            lp_security_attributes: *const c_void,
            phk_result: *mut isize,
            lpdw_disposition: *mut u32,
        ) -> i32;
        fn RegQueryValueExW(
            hkey: isize,
            lp_value_name: *const u16,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegSetValueExW(
            hkey: isize,
            lp_value_name: *const u16,
            reserved: u32,
            dw_type: u32,
            lp_data: *const u8,
            cb_data: u32,
        ) -> i32;
        fn RegDeleteValueW(hkey: isize, lp_value_name: *const u16) -> i32;
        fn RegCloseKey(hkey: isize) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(
            ui_action: u32,
            ui_param: u32,
            pv_param: *mut c_void,
            f_win_ini: u32,
        ) -> i32;
    }

    fn root_hkey(hive: Hive) -> isize {
        match hive {
            Hive::Hkcu => HKEY_CURRENT_USER,
            Hive::Hklm => HKEY_LOCAL_MACHINE,
        }
    }

    pub fn windows_build_number() -> u32 {
        let target = TargetKind::RegString {
            hive: Hive::Hklm,
            path: r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            name: "CurrentBuildNumber",
            on: "",
            off: "",
        };
        match WinSystemStore.read(&target) {
            Ok(Some(RegValue::Text(s))) => s.trim().parse().unwrap_or(22621),
            _ => 22621,
        }
    }

    #[derive(Debug, Default)]
    pub struct WinSystemStore;

    impl SystemStore for WinSystemStore {
        fn read(&self, target: &TargetKind) -> Result<Option<RegValue>, TweakError> {
            match *target {
                TargetKind::Spi { get_action, .. } => unsafe {
                    let mut val: i32 = 0;
                    let ok = SystemParametersInfoW(
                        get_action,
                        0,
                        (&mut val as *mut i32).cast(),
                        0,
                    );
                    if ok == 0 {
                        Err(TweakError::Io(format!("SPI 0x{get_action:X} falhou")))
                    } else {
                        Ok(Some(RegValue::Bool(val != 0)))
                    }
                },
                TargetKind::RegDword { hive, path, name, .. }
                | TargetKind::RegString { hive, path, name, .. }
                | TargetKind::RegCompositeDirectX { hive, path, name }
                | TargetKind::RegCompositeSettingsHome { hive, path, name } => unsafe {
                    let sub = wide(path);
                    let mut hkey: isize = 0;
                    let rc = RegOpenKeyExW(root_hkey(hive), sub.as_ptr(), 0, KEY_READ, &mut hkey);
                    if rc == ERROR_FILE_NOT_FOUND {
                        return Ok(None);
                    }
                    if rc != ERROR_SUCCESS {
                        return Err(TweakError::Io(format!("RegOpenKeyExW={rc}")));
                    }
                    let val_name = wide(name);
                    let mut ty: u32 = 0;
                    let mut size: u32 = 0;
                    let rc_q = RegQueryValueExW(
                        hkey,
                        val_name.as_ptr(),
                        null_mut(),
                        &mut ty,
                        null_mut(),
                        &mut size,
                    );
                    if rc_q == ERROR_FILE_NOT_FOUND {
                        RegCloseKey(hkey);
                        return Ok(None);
                    }
                    if rc_q != ERROR_SUCCESS {
                        RegCloseKey(hkey);
                        return Err(TweakError::Io(format!("RegQueryValueExW={rc_q}")));
                    }
                    let mut buf = vec![0u8; size as usize];
                    let rc_read = RegQueryValueExW(
                        hkey,
                        val_name.as_ptr(),
                        null_mut(),
                        &mut ty,
                        buf.as_mut_ptr(),
                        &mut size,
                    );
                    RegCloseKey(hkey);
                    if rc_read != ERROR_SUCCESS {
                        return Err(TweakError::Io(format!("RegQueryValueExW={rc_read}")));
                    }
                    match ty {
                        REG_DWORD if buf.len() >= 4 => {
                            let n = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
                            Ok(Some(RegValue::Dword(n)))
                        }
                        REG_SZ => {
                            let u16s: Vec<u16> = buf
                                .chunks_exact(2)
                                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                                .collect();
                            let len = u16s.iter().position(|&c| c == 0).unwrap_or(u16s.len());
                            Ok(Some(RegValue::Text(String::from_utf16_lossy(&u16s[..len]))))
                        }
                        _ => Ok(None),
                    }
                },
            }
        }

        fn write(&mut self, target: &TargetKind, value: Option<&RegValue>) -> Result<(), TweakError> {
            match *target {
                TargetKind::Spi { set_action, .. } => unsafe {
                    let Some(RegValue::Bool(enabled)) = value else {
                        return Ok(());
                    };
                    let param = if *enabled { 1usize } else { 0usize } as *mut c_void;
                    let ok = SystemParametersInfoW(
                        set_action,
                        0,
                        param,
                        SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
                    );
                    if ok == 0 {
                        Err(TweakError::Io(format!("SPI 0x{set_action:X} falhou")))
                    } else {
                        Ok(())
                    }
                },
                TargetKind::RegDword { hive, path, name, .. }
                | TargetKind::RegString { hive, path, name, .. }
                | TargetKind::RegCompositeDirectX { hive, path, name }
                | TargetKind::RegCompositeSettingsHome { hive, path, name } => unsafe {
                    let sub = wide(path);
                    let mut hkey: isize = 0;
                    let rc = RegCreateKeyExW(
                        root_hkey(hive),
                        sub.as_ptr(),
                        0,
                        std::ptr::null(),
                        0,
                        KEY_SET_VALUE,
                        std::ptr::null(),
                        &mut hkey,
                        null_mut(),
                    );
                    if rc != ERROR_SUCCESS {
                        return Err(TweakError::Io(format!(
                            "RegCreateKeyExW={rc} (pode exigir administrador)"
                        )));
                    }
                    let val_name = wide(name);
                    let rc_w = match value {
                        None => {
                            let d = RegDeleteValueW(hkey, val_name.as_ptr());
                            if d == ERROR_FILE_NOT_FOUND {
                                ERROR_SUCCESS
                            } else {
                                d
                            }
                        }
                        Some(RegValue::Dword(n)) => {
                            let bytes = n.to_le_bytes();
                            RegSetValueExW(
                                hkey,
                                val_name.as_ptr(),
                                0,
                                REG_DWORD,
                                bytes.as_ptr(),
                                bytes.len() as u32,
                            )
                        }
                        Some(RegValue::Text(s)) => {
                            let w = wide(s);
                            RegSetValueExW(
                                hkey,
                                val_name.as_ptr(),
                                0,
                                REG_SZ,
                                w.as_ptr().cast(),
                                (w.len() * 2) as u32,
                            )
                        }
                        Some(RegValue::Bool(_)) => ERROR_SUCCESS,
                    };
                    RegCloseKey(hkey);
                    if rc_w != ERROR_SUCCESS {
                        Err(TweakError::Io(format!("RegSetValueExW={rc_w}")))
                    } else {
                        Ok(())
                    }
                },
            }
        }
    }

    const RUN_KEY_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN_VALUE_NAME: &str = "CoreShift";

    /// Lê se o CoreShift está configurado para iniciar com a sessão do Windows (HKCU\...\Run).
    pub fn read_autostart_enabled() -> bool {
        let target = TargetKind::RegString {
            hive: Hive::Hkcu,
            path: RUN_KEY_PATH,
            name: RUN_VALUE_NAME,
            on: "",
            off: "",
        };
        matches!(
            WinSystemStore.read(&target),
            Ok(Some(RegValue::Text(s))) if !s.trim().is_empty()
        )
    }

    /// Ativa ou desativa a inicialização com o Windows em HKCU\...\Run usando `--minimized`.
    pub fn set_autostart_enabled(enable: bool, exe_path: &str) -> Result<(), String> {
        let target = TargetKind::RegString {
            hive: Hive::Hkcu,
            path: RUN_KEY_PATH,
            name: RUN_VALUE_NAME,
            on: "",
            off: "",
        };
        let value = if enable {
            let trimmed = exe_path.trim();
            if trimmed.is_empty() {
                return Err("Caminho do executável indisponível.".into());
            }
            Some(RegValue::Text(format!("\"{trimmed}\" --minimized")))
        } else {
            None
        };
        WinSystemStore
            .write(&target, value.as_ref())
            .map_err(|e| format!("Falha ao atualizar inicialização: {e:?}"))
    }

    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub struct DvrStatus {
        pub game_bar_installed: Option<bool>,
        pub service_disabled: Option<bool>,
        pub policy_blocked: bool,
        pub game_mode_policy_blocked: bool,
        pub win_g_hotkey_disabled: bool,
    }

    fn check_game_bar_package_installed() -> Option<bool> {
        let sub = wide(
            r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages",
        );
        let mut hkey: isize = 0;
        let rc = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                sub.as_ptr(),
                0,
                KEY_ENUMERATE_SUB_KEYS,
                &mut hkey,
            )
        };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let mut idx = 0u32;
        let mut buf = [0u16; 260];
        let mut found = false;
        loop {
            let mut len = buf.len() as u32;
            let r = unsafe {
                RegEnumKeyExW(
                    hkey,
                    idx,
                    buf.as_mut_ptr(),
                    &mut len,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            if r == ERROR_NO_MORE_ITEMS {
                break;
            }
            if r != ERROR_SUCCESS {
                break;
            }
            let name = String::from_utf16_lossy(&buf[..len as usize]);
            if name
                .to_ascii_lowercase()
                .starts_with("microsoft.xboxgamingoverlay_")
            {
                found = true;
                break;
            }
            idx += 1;
        }
        unsafe {
            RegCloseKey(hkey);
        }
        Some(found)
    }

    /// Lê ao vivo (somente-leitura) o estado real do Game Bar, serviço DVR e políticas do Windows 11.
    pub fn read_dvr_status() -> DvrStatus {
        let svc_start = TargetKind::RegDword {
            hive: Hive::Hklm,
            path: r"SYSTEM\CurrentControlSet\Services\BcastDVRUserService",
            name: "Start",
            on: 3,
            off: 4,
        };
        let service_disabled = match WinSystemStore.read(&svc_start) {
            Ok(Some(RegValue::Dword(4))) => Some(true),
            Ok(Some(RegValue::Dword(_))) => Some(false),
            _ => None,
        };
        let allow_dvr = TargetKind::RegDword {
            hive: Hive::Hklm,
            path: r"SOFTWARE\Policies\Microsoft\Windows\GameDVR",
            name: "AllowGameDVR",
            on: 1,
            off: 0,
        };
        let policy_blocked = matches!(WinSystemStore.read(&allow_dvr), Ok(Some(RegValue::Dword(0))));
        let allow_gm = TargetKind::RegDword {
            hive: Hive::Hklm,
            path: r"SOFTWARE\Policies\Microsoft\Windows\GameDVR",
            name: "AllowAutoGameMode",
            on: 1,
            off: 0,
        };
        let game_mode_policy_blocked =
            matches!(WinSystemStore.read(&allow_gm), Ok(Some(RegValue::Dword(0))));
        let hotkeys = TargetKind::RegString {
            hive: Hive::Hkcu,
            path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
            name: "DisabledHotkeys",
            on: "",
            off: "",
        };
        let win_g_hotkey_disabled = matches!(
            WinSystemStore.read(&hotkeys),
            Ok(Some(RegValue::Text(s))) if s.chars().any(|c| c.eq_ignore_ascii_case(&'G'))
        );
        DvrStatus {
            game_bar_installed: check_game_bar_package_installed(),
            service_disabled,
            policy_blocked,
            game_mode_policy_blocked,
            win_g_hotkey_disabled,
        }
    }

    fn update_disabled_hotkeys_str(existing: Option<&str>, disable_g: bool) -> Option<String> {
        let mut out: String = existing
            .unwrap_or("")
            .chars()
            .filter(|c| !c.eq_ignore_ascii_case(&'G'))
            .collect();
        if disable_g {
            out.push('G');
        }
        if out.is_empty() { None } else { Some(out) }
    }

    /// Bloqueia ou libera o atalho Win+G no Explorer (HKCU\...\Explorer\Advanced → DisabledHotkeys).
    pub fn set_win_g_hotkey_disabled(disable: bool) -> Result<DvrStatus, String> {
        let target = TargetKind::RegString {
            hive: Hive::Hkcu,
            path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
            name: "DisabledHotkeys",
            on: "",
            off: "",
        };
        let current = match WinSystemStore.read(&target) {
            Ok(Some(RegValue::Text(s))) => Some(s),
            _ => None,
        };
        let next = update_disabled_hotkeys_str(current.as_deref(), disable).map(RegValue::Text);
        WinSystemStore
            .write(&target, next.as_ref())
            .map_err(|e| format!("Falha ao atualizar DisabledHotkeys: {e:?}"))?;
        Ok(read_dvr_status())
    }

    #[derive(Debug, Default, Clone, PartialEq, Eq)]
    struct DvrBackup {
        svc_start: Option<Option<u32>>,
        allow_game_dvr: Option<Option<u32>>,
        app_capture: Option<Option<u32>>,
        historical_capture: Option<Option<u32>>,
        game_dvr_enabled: Option<Option<u32>>,
    }

    fn dvr_backup_path() -> Option<std::path::PathBuf> {
        std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_absolute())
            .map(|p| p.join("CoreShift").join("dvr-backup.ini"))
    }

    fn read_dword(target: &TargetKind) -> Option<u32> {
        match WinSystemStore.read(target) {
            Ok(Some(RegValue::Dword(v))) => Some(v),
            _ => None,
        }
    }

    fn encode_opt_u32(v: Option<u32>) -> String {
        match v {
            Some(n) => n.to_string(),
            None => "missing".to_string(),
        }
    }

    fn decode_opt_u32(s: &str) -> Option<Option<u32>> {
        if s == "missing" {
            Some(None)
        } else {
            s.parse::<u32>().ok().map(Some)
        }
    }

    fn load_dvr_backup() -> DvrBackup {
        let Some(path) = dvr_backup_path() else {
            return DvrBackup::default();
        };
        let Ok(raw) = std::fs::read_to_string(path) else {
            return DvrBackup::default();
        };
        let mut b = DvrBackup::default();
        for line in raw.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            match k.trim() {
                "svc_start" => b.svc_start = decode_opt_u32(v.trim()),
                "allow_game_dvr" => b.allow_game_dvr = decode_opt_u32(v.trim()),
                "app_capture" => b.app_capture = decode_opt_u32(v.trim()),
                "historical_capture" => b.historical_capture = decode_opt_u32(v.trim()),
                "game_dvr_enabled" => b.game_dvr_enabled = decode_opt_u32(v.trim()),
                _ => {}
            }
        }
        b
    }

    fn save_dvr_backup(b: &DvrBackup) {
        let Some(path) = dvr_backup_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut out = String::new();
        if let Some(v) = b.svc_start {
            out.push_str(&format!("svc_start={}\n", encode_opt_u32(v)));
        }
        if let Some(v) = b.allow_game_dvr {
            out.push_str(&format!("allow_game_dvr={}\n", encode_opt_u32(v)));
        }
        if let Some(v) = b.app_capture {
            out.push_str(&format!("app_capture={}\n", encode_opt_u32(v)));
        }
        if let Some(v) = b.historical_capture {
            out.push_str(&format!("historical_capture={}\n", encode_opt_u32(v)));
        }
        if let Some(v) = b.game_dvr_enabled {
            out.push_str(&format!("game_dvr_enabled={}\n", encode_opt_u32(v)));
        }
        let _ = std::fs::write(path, out);
    }

    fn ensure_dvr_backup_captured(capture_service: bool, capture_hkcu: bool) {
        let mut b = load_dvr_backup();
        let mut changed = false;
        if capture_service {
            if b.svc_start.is_none() {
                let t = TargetKind::RegDword {
                    hive: Hive::Hklm,
                    path: r"SYSTEM\CurrentControlSet\Services\BcastDVRUserService",
                    name: "Start",
                    on: 3,
                    off: 4,
                };
                b.svc_start = Some(read_dword(&t));
                changed = true;
            }
            if b.allow_game_dvr.is_none() {
                let t = TargetKind::RegDword {
                    hive: Hive::Hklm,
                    path: r"SOFTWARE\Policies\Microsoft\Windows\GameDVR",
                    name: "AllowGameDVR",
                    on: 1,
                    off: 0,
                };
                b.allow_game_dvr = Some(read_dword(&t));
                changed = true;
            }
        }
        if capture_hkcu {
            if b.app_capture.is_none() {
                let t = TargetKind::RegDword {
                    hive: Hive::Hkcu,
                    path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\GameDVR",
                    name: "AppCaptureEnabled",
                    on: 1,
                    off: 0,
                };
                b.app_capture = Some(read_dword(&t));
                changed = true;
            }
            if b.historical_capture.is_none() {
                let t = TargetKind::RegDword {
                    hive: Hive::Hkcu,
                    path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\GameDVR",
                    name: "HistoricalCaptureEnabled",
                    on: 1,
                    off: 0,
                };
                b.historical_capture = Some(read_dword(&t));
                changed = true;
            }
            if b.game_dvr_enabled.is_none() {
                let t = TargetKind::RegDword {
                    hive: Hive::Hkcu,
                    path: r"System\GameConfigStore",
                    name: "GameDVR_Enabled",
                    on: 1,
                    off: 0,
                };
                b.game_dvr_enabled = Some(read_dword(&t));
                changed = true;
            }
        }
        if changed {
            save_dvr_backup(&b);
        }
    }

    /// Remove o pacote AppX do Game Bar (Microsoft.XboxGamingOverlay) desta conta (sem UAC)
    /// e desativa AppCaptureEnabled / GameDVR_Enabled preservando backup prévio.
    pub fn remove_game_bar_for_user() -> Result<DvrStatus, String> {
        ensure_dvr_backup_captured(false, true);
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let out = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "Stop-Process -Name GameBar,GameBarFTServer -Force -ErrorAction SilentlyContinue; Get-AppxPackage Microsoft.XboxGamingOverlay | Remove-AppxPackage -ErrorAction Stop",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Falha ao executar PowerShell: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "Não foi possível remover o Game Bar desta conta.".into()
            } else {
                err
            });
        }
        let mut store = WinSystemStore;
        let silence: &[TargetKind] = &[
            TargetKind::RegDword {
                hive: Hive::Hkcu,
                path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\GameDVR",
                name: "AppCaptureEnabled",
                on: 1,
                off: 0,
            },
            TargetKind::RegDword {
                hive: Hive::Hkcu,
                path: r"System\GameConfigStore",
                name: "GameDVR_Enabled",
                on: 1,
                off: 0,
            },
        ];
        for t in silence {
            let _ = store.write(t, Some(&RegValue::Dword(0)));
        }
        Ok(read_dvr_status())
    }

    /// Restaura as preferências de captura do usuário (HKCU, sem UAC) a partir do backup salvo,
    /// ou para o padrão do Windows caso não exista backup anterior.
    pub fn restore_capture_settings() -> Result<(), String> {
        let backup = load_dvr_backup();
        let mut store = WinSystemStore;
        let app_val = match backup.app_capture {
            Some(Some(v)) => Some(RegValue::Dword(v)),
            Some(None) => None,
            None => Some(RegValue::Dword(1)),
        };
        let hist_val = match backup.historical_capture {
            Some(Some(v)) => Some(RegValue::Dword(v)),
            Some(None) => None,
            None => Some(RegValue::Dword(0)),
        };
        let dvr_val = match backup.game_dvr_enabled {
            Some(Some(v)) => Some(RegValue::Dword(v)),
            Some(None) => None,
            None => Some(RegValue::Dword(1)),
        };
        let targets: &[(TargetKind, Option<RegValue>)] = &[
            (
                TargetKind::RegDword {
                    hive: Hive::Hkcu,
                    path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\GameDVR",
                    name: "AppCaptureEnabled",
                    on: 1,
                    off: 0,
                },
                app_val,
            ),
            (
                TargetKind::RegDword {
                    hive: Hive::Hkcu,
                    path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\GameDVR",
                    name: "HistoricalCaptureEnabled",
                    on: 1,
                    off: 0,
                },
                hist_val,
            ),
            (
                TargetKind::RegDword {
                    hive: Hive::Hkcu,
                    path: r"System\GameConfigStore",
                    name: "GameDVR_Enabled",
                    on: 1,
                    off: 0,
                },
                dvr_val,
            ),
        ];
        for (target, val) in targets {
            store
                .write(target, val.as_ref())
                .map_err(|e| format!("Falha ao restaurar captura: {e:?}"))?;
        }
        Ok(())
    }

    /// Desativa ou restaura o serviço BcastDVRUserService + política AllowGameDVR via UAC,
    /// salvando e respeitando o backup anterior antes da primeira escrita.
    pub fn set_dvr_service_disabled(disable: bool) -> Result<DvrStatus, String> {
        if disable {
            ensure_dvr_backup_captured(true, true);
        }
        let backup = load_dvr_backup();
        let params_str = if disable {
            r#"/c reg add "HKLM\SYSTEM\CurrentControlSet\Services\BcastDVRUserService" /v Start /t REG_DWORD /d 4 /f & reg add "HKLM\SOFTWARE\Policies\Microsoft\Windows\GameDVR" /v AllowGameDVR /t REG_DWORD /d 0 /f"#.to_string()
        } else {
            let start_val = backup.svc_start.flatten().filter(|&v| v != 4).unwrap_or(3);
            let policy_cmd = match backup.allow_game_dvr {
                Some(Some(prev)) => format!(
                    r#"reg add "HKLM\SOFTWARE\Policies\Microsoft\Windows\GameDVR" /v AllowGameDVR /t REG_DWORD /d {prev} /f"#
                ),
                _ => r#"reg delete "HKLM\SOFTWARE\Policies\Microsoft\Windows\GameDVR" /v AllowGameDVR /f"#.to_string(),
            };
            format!(
                r#"/c reg add "HKLM\SYSTEM\CurrentControlSet\Services\BcastDVRUserService" /v Start /t REG_DWORD /d {start_val} /f & {policy_cmd}"#
            )
        };
        let verb = wide("runas");
        let file = wide("cmd.exe");
        let params = wide(&params_str);
        let mut info = ShellExecuteInfoW {
            cb_size: std::mem::size_of::<ShellExecuteInfoW>() as u32,
            f_mask: SEE_MASK_NOCLOSEPROCESS,
            hwnd: 0,
            lp_verb: verb.as_ptr(),
            lp_file: file.as_ptr(),
            lp_parameters: params.as_ptr(),
            lp_directory: std::ptr::null(),
            n_show: SW_HIDE,
            h_inst_app: 0,
            lp_id_list: null_mut(),
            lp_class: std::ptr::null(),
            hkey_class: 0,
            dw_hot_key: 0,
            h_monitor: 0,
            h_process: 0,
        };
        let ok = unsafe { ShellExecuteExW(&mut info) };
        if ok == 0 {
            return Err("Elevação UAC cancelada ou recusada.".into());
        }
        if info.h_process != 0 {
            unsafe {
                WaitForSingleObject(info.h_process, INFINITE);
                CloseHandle(info.h_process);
            }
        }
        Ok(read_dvr_status())
    }

    /// Abre a página oficial do Xbox Game Bar na Microsoft Store.
    pub fn open_game_bar_store() {
        let verb = wide("open");
        let file = wide("ms-windows-store://pdp/?ProductId=9nzkpstsnw4p");
        let mut info = ShellExecuteInfoW {
            cb_size: std::mem::size_of::<ShellExecuteInfoW>() as u32,
            f_mask: 0,
            hwnd: 0,
            lp_verb: verb.as_ptr(),
            lp_file: file.as_ptr(),
            lp_parameters: std::ptr::null(),
            lp_directory: std::ptr::null(),
            n_show: SW_SHOWNORMAL,
            h_inst_app: 0,
            lp_id_list: null_mut(),
            lp_class: std::ptr::null(),
            hkey_class: 0,
            dw_hot_key: 0,
            h_monitor: 0,
            h_process: 0,
        };
        unsafe {
            let _ = ShellExecuteExW(&mut info);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use coreshift_core::tweaks::find_spec;

        #[test]
        fn reads_windows_build_and_hkcu_game_mode_readonly() {
            let build = windows_build_number();
            assert!(build >= 19041);
            let spec = find_spec("GameMode").unwrap();
            let _ = WinSystemStore.read(&spec.targets[0]).unwrap();
            let _ = read_autostart_enabled();
            let _ = read_dvr_status();
            assert_eq!(
                update_disabled_hotkeys_str(Some("RS"), true).as_deref(),
                Some("RSG")
            );
            assert_eq!(
                update_disabled_hotkeys_str(Some("RSG"), false).as_deref(),
                Some("RS")
            );
            assert_eq!(update_disabled_hotkeys_str(Some("g"), false), None);
        }
    }
}

#[cfg(windows)]
pub use imp::{
    DvrStatus, WinSystemStore, open_game_bar_store, read_autostart_enabled, read_dvr_status,
    remove_game_bar_for_user, restore_capture_settings, set_autostart_enabled,
    set_dvr_service_disabled, set_win_g_hotkey_disabled, windows_build_number,
};
