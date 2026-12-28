//! Leitor nativo de processos: captura caminho completo e instante UTC de criação no mesmo handle.
use coreshift_core::{
    profiles::{ProfileCatalog, extract_process_name, matches_executable, normalize_exe_path},
    recovery::InstanceId,
    sessions::{ProcessObservation, ProcessProbe},
};

#[cfg(windows)]
mod imp {
    use super::*;
    use std::collections::HashMap;

    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const INVALID_HANDLE_VALUE: isize = -1;

    #[repr(C)]
    struct FileTime {
        dw_low_date_time: u32,
        dw_high_date_time: u32,
    }

    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(dw_flags: u32, th32_process_id: u32) -> isize;
        fn Process32FirstW(h_snapshot: isize, lppe: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(h_snapshot: isize, lppe: *mut ProcessEntry32W) -> i32;
        fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> isize;
        fn QueryFullProcessImageNameW(
            h_process: isize,
            dw_flags: u32,
            lp_exe_name: *mut u16,
            lpdw_size: *mut u32,
        ) -> i32;
        fn GetProcessTimes(
            h_process: isize,
            lp_creation_time: *mut FileTime,
            lp_exit_time: *mut FileTime,
            lp_kernel_time: *mut FileTime,
            lp_user_time: *mut FileTime,
        ) -> i32;
        fn CloseHandle(h_object: isize) -> i32;
        fn GetCurrentProcessId() -> u32;
    }

    fn decode_wide_cstr(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }

    pub fn read_process_identity(pid: u32) -> Option<InstanceId> {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle == 0 {
                return None;
            }
            let mut path_buf = [0u16; 1024];
            let mut size = path_buf.len() as u32;
            let ok_path = QueryFullProcessImageNameW(handle, 0, path_buf.as_mut_ptr(), &mut size);
            let mut creation = FileTime {
                dw_low_date_time: 0,
                dw_high_date_time: 0,
            };
            let mut exit = FileTime {
                dw_low_date_time: 0,
                dw_high_date_time: 0,
            };
            let mut kernel = FileTime {
                dw_low_date_time: 0,
                dw_high_date_time: 0,
            };
            let mut user = FileTime {
                dw_low_date_time: 0,
                dw_high_date_time: 0,
            };
            let ok_time = GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user);
            CloseHandle(handle);
            if ok_path == 0 || ok_time == 0 {
                return None;
            }
            let path = String::from_utf16_lossy(&path_buf[..size as usize]);
            let ticks = ((creation.dw_high_date_time as u64) << 32) | (creation.dw_low_date_time as u64);
            // FILETIME está em intervalos de 100 ns.
            let ns = ticks.saturating_mul(100);
            Some(InstanceId::new(path, pid, ns))
        }
    }

    pub fn read_current_process_identity() -> Option<InstanceId> {
        let pid = unsafe { GetCurrentProcessId() };
        read_process_identity(pid)
    }

    #[derive(Debug, Default)]
    pub struct WinProcessProbe;

    impl ProcessProbe for WinProcessProbe {
        fn observe(&self, catalog: &ProfileCatalog) -> ProcessObservation {
            let mut by_name: HashMap<String, Vec<(String, String)>> = HashMap::new();
            for p in catalog.iter() {
                by_name
                    .entry(p.process_name.to_ascii_lowercase())
                    .or_default()
                    .push((p.id.clone(), p.normalized_exe_path()));
            }
            if by_name.is_empty() {
                return ProcessObservation::default();
            }

            let mut obs = ProcessObservation::default();
            unsafe {
                let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
                if snap == INVALID_HANDLE_VALUE || snap == 0 {
                    return obs;
                }
                let mut entry: ProcessEntry32W = std::mem::zeroed();
                entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
                if Process32FirstW(snap, &mut entry) != 0 {
                    loop {
                        let exe_file = decode_wide_cstr(&entry.sz_exe_file);
                        let name = extract_process_name(&exe_file).to_ascii_lowercase();
                        if let Some(candidates) = by_name.get(&name) {
                            match read_process_identity(entry.th32_process_id) {
                                Some(inst) => {
                                    let norm = normalize_exe_path(&inst.exe_path);
                                    if candidates
                                        .iter()
                                        .any(|(_, expected)| matches_executable(expected, &norm))
                                    {
                                        obs.instances.push(inst);
                                    }
                                }
                                None => {
                                    for (profile_id, _) in candidates {
                                        if !obs.inconclusive_profiles.contains(profile_id) {
                                            obs.inconclusive_profiles.push(profile_id.clone());
                                        }
                                    }
                                }
                            }
                        }
                        if Process32NextW(snap, &mut entry) == 0 {
                            break;
                        }
                    }
                }
                CloseHandle(snap);
            }
            obs
        }
    }

    #[repr(C)]
    struct ProcessMemoryCountersEx {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
        private_usage: usize,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct SelfHealth {
        pub private_kb: u64,
        pub working_set_kb: u64,
        pub handles: u32,
        pub gdi_objects: u32,
        pub user_objects: u32,
    }

    impl std::fmt::Display for SelfHealth {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(
                f,
                "priv={:.1}MB,ws={:.1}MB,handles={},gdi={},user={}",
                self.private_kb as f64 / 1024.0,
                self.working_set_kb as f64 / 1024.0,
                self.handles,
                self.gdi_objects,
                self.user_objects
            )
        }
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetProcessHandleCount(h_process: isize, pdw_handle_count: *mut u32) -> i32;
        fn K32GetProcessMemoryInfo(
            h_process: isize,
            ppsmem_counters: *mut ProcessMemoryCountersEx,
            cb: u32,
        ) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetGuiResources(h_process: isize, ui_flags: u32) -> u32;
    }

    /// Lê telemetria somente-leitura do próprio processo CoreShift (RAM, handles, GDI e USER).
    pub fn read_self_health() -> SelfHealth {
        const GR_GDIOBJECTS: u32 = 0;
        const GR_USEROBJECTS: u32 = 1;
        unsafe {
            let proc = GetCurrentProcess();
            let mut handles = 0u32;
            let _ = GetProcessHandleCount(proc, &mut handles);
            let gdi_objects = GetGuiResources(proc, GR_GDIOBJECTS);
            let user_objects = GetGuiResources(proc, GR_USEROBJECTS);
            let mut mem: ProcessMemoryCountersEx = std::mem::zeroed();
            mem.cb = std::mem::size_of::<ProcessMemoryCountersEx>() as u32;
            let (private_kb, working_set_kb) =
                if K32GetProcessMemoryInfo(proc, &mut mem, mem.cb) != 0 {
                    (
                        (mem.private_usage / 1024) as u64,
                        (mem.working_set_size / 1024) as u64,
                    )
                } else {
                    (0, 0)
                };
            SelfHealth {
                private_kb,
                working_set_kb,
                handles,
                gdi_objects,
                user_objects,
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn current_process_has_expected_executable_and_creation_time() {
            let current = read_current_process_identity().unwrap();
            assert_eq!(current.pid, std::process::id());
            assert!(current.started_at_utc_ns > 0);
            assert!(current.exe_path.ends_with(".exe"));
        }

        #[test]
        fn reads_self_health_metrics_readonly() {
            let health = read_self_health();
            assert!(health.private_kb > 0);
            assert!(health.working_set_kb > 0);
            assert!(health.handles > 0);
        }
    }
}

#[cfg(windows)]
pub use imp::{
    SelfHealth, WinProcessProbe, read_current_process_identity, read_process_identity,
    read_self_health,
};
