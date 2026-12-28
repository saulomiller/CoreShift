//! Adaptador nativo de prioridades de CPU (kernel32) e GPU (D3DKMT em gdi32).
use coreshift_core::{
    recovery::InstanceId,
    resources::{PriorityAdapter, PriorityKind, PriorityLevel, ResourceError},
};

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::wide;
    use std::ffi::c_void;

    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const PROCESS_SET_INFORMATION: u32 = 0x0200;

    const IDLE_PRIORITY_CLASS: u32 = 0x0000_0040;
    const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
    const NORMAL_PRIORITY_CLASS: u32 = 0x0000_0020;
    const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x0000_8000;
    const HIGH_PRIORITY_CLASS: u32 = 0x0000_0080;
    const REALTIME_PRIORITY_CLASS: u32 = 0x0000_0100;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn CloseHandle(handle: isize) -> i32;
        fn GetPriorityClass(h_process: isize) -> u32;
        fn SetPriorityClass(h_process: isize, dw_priority_class: u32) -> i32;
        fn GetModuleHandleW(lp_module_name: *const u16) -> isize;
        fn LoadLibraryW(lp_lib_file_name: *const u16) -> isize;
        fn GetProcAddress(h_module: isize, lp_proc_name: *const u8) -> *const c_void;
    }

    type GetGpuFn = unsafe extern "system" fn(isize, *mut i32) -> i32;
    type SetGpuFn = unsafe extern "system" fn(isize, i32) -> i32;

    fn gdi32_proc(name: &[u8]) -> Option<*const c_void> {
        unsafe {
            let lib = wide("gdi32.dll");
            let mut hmod = GetModuleHandleW(lib.as_ptr());
            if hmod == 0 {
                hmod = LoadLibraryW(lib.as_ptr());
            }
            if hmod == 0 {
                return None;
            }
            let ptr = GetProcAddress(hmod, name.as_ptr());
            if ptr.is_null() { None } else { Some(ptr) }
        }
    }

    fn cpu_from_win(raw: u32) -> Option<PriorityLevel> {
        match raw {
            IDLE_PRIORITY_CLASS => Some(PriorityLevel::Idle),
            BELOW_NORMAL_PRIORITY_CLASS => Some(PriorityLevel::BelowNormal),
            NORMAL_PRIORITY_CLASS => Some(PriorityLevel::Normal),
            ABOVE_NORMAL_PRIORITY_CLASS => Some(PriorityLevel::AboveNormal),
            HIGH_PRIORITY_CLASS => Some(PriorityLevel::High),
            REALTIME_PRIORITY_CLASS => Some(PriorityLevel::Realtime),
            _ => None,
        }
    }

    fn cpu_to_win(level: PriorityLevel) -> Option<u32> {
        match level {
            PriorityLevel::Idle => Some(IDLE_PRIORITY_CLASS),
            PriorityLevel::BelowNormal => Some(BELOW_NORMAL_PRIORITY_CLASS),
            PriorityLevel::Normal => Some(NORMAL_PRIORITY_CLASS),
            PriorityLevel::AboveNormal => Some(ABOVE_NORMAL_PRIORITY_CLASS),
            PriorityLevel::High => Some(HIGH_PRIORITY_CLASS),
            PriorityLevel::Realtime => None,
        }
    }

    fn gpu_from_win(raw: i32) -> Option<PriorityLevel> {
        match raw {
            0 => Some(PriorityLevel::Idle),
            1 => Some(PriorityLevel::BelowNormal),
            2 => Some(PriorityLevel::Normal),
            3 => Some(PriorityLevel::AboveNormal),
            4 => Some(PriorityLevel::High),
            5 => Some(PriorityLevel::Realtime),
            _ => None,
        }
    }

    fn gpu_to_win(level: PriorityLevel) -> Option<i32> {
        match level {
            PriorityLevel::Idle => Some(0),
            PriorityLevel::BelowNormal => Some(1),
            PriorityLevel::Normal => Some(2),
            PriorityLevel::AboveNormal => Some(3),
            PriorityLevel::High => Some(4),
            PriorityLevel::Realtime => None,
        }
    }

    #[derive(Debug, Default)]
    pub struct WinPriorityAdapter;

    impl PriorityAdapter for WinPriorityAdapter {
        fn read_priority(
            &self,
            instance: &InstanceId,
            kind: PriorityKind,
        ) -> Result<PriorityLevel, ResourceError> {
            unsafe {
                let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, instance.pid);
                if handle == 0 {
                    return Err(ResourceError::Failed("OpenProcess falhou".into()));
                }
                let result = match kind {
                    PriorityKind::Cpu => {
                        let raw = GetPriorityClass(handle);
                        cpu_from_win(raw)
                            .ok_or_else(|| ResourceError::Failed(format!("classe CPU={raw}")))
                    }
                    PriorityKind::Gpu => {
                        let Some(ptr) =
                            gdi32_proc(b"D3DKMTGetProcessSchedulingPriorityClass\0")
                        else {
                            CloseHandle(handle);
                            return Err(ResourceError::Failed("D3DKMT indisponível".into()));
                        };
                        let func: GetGpuFn = std::mem::transmute(ptr);
                        let mut raw = 0i32;
                        let status = func(handle, &mut raw);
                        if status == 0 {
                            gpu_from_win(raw)
                                .ok_or_else(|| ResourceError::Failed(format!("classe GPU={raw}")))
                        } else {
                            Err(ResourceError::NotReady)
                        }
                    }
                };
                CloseHandle(handle);
                result
            }
        }

        fn set_priority(
            &mut self,
            instance: &InstanceId,
            kind: PriorityKind,
            level: PriorityLevel,
        ) -> Result<(), ResourceError> {
            unsafe {
                let handle = OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_INFORMATION,
                    0,
                    instance.pid,
                );
                if handle == 0 {
                    return Err(ResourceError::Failed("OpenProcess(SET) falhou".into()));
                }
                let result = match kind {
                    PriorityKind::Cpu => {
                        let Some(raw) = cpu_to_win(level) else {
                            CloseHandle(handle);
                            return Err(ResourceError::Failed("Realtime não permitido".into()));
                        };
                        if SetPriorityClass(handle, raw) != 0 {
                            Ok(())
                        } else {
                            Err(ResourceError::Failed("SetPriorityClass falhou".into()))
                        }
                    }
                    PriorityKind::Gpu => {
                        let Some(raw) = gpu_to_win(level) else {
                            CloseHandle(handle);
                            return Err(ResourceError::Failed("Realtime não permitido".into()));
                        };
                        let Some(ptr) =
                            gdi32_proc(b"D3DKMTSetProcessSchedulingPriorityClass\0")
                        else {
                            CloseHandle(handle);
                            return Err(ResourceError::Failed("D3DKMT indisponível".into()));
                        };
                        let func: SetGpuFn = std::mem::transmute(ptr);
                        let status = func(handle, raw);
                        if status == 0 {
                            Ok(())
                        } else {
                            Err(ResourceError::NotReady)
                        }
                    }
                };
                CloseHandle(handle);
                result
            }
        }
    }
}

#[cfg(windows)]
pub use imp::WinPriorityAdapter;
