//! Adaptador nativo de planos de energia via powrprof.dll.
use coreshift_core::resources::{PowerPlanAdapter, ResourceError};

#[cfg(windows)]
mod imp {
    use super::*;
    use coreshift_core::resources::PowerPlanInfo;
    use std::{
        ffi::c_void,
        ptr::{null, null_mut},
        sync::OnceLock,
    };

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    type PowerGetActiveSchemeFn = unsafe extern "system" fn(isize, *mut *mut Guid) -> u32;
    type PowerSetActiveSchemeFn = unsafe extern "system" fn(isize, *const Guid) -> u32;
    type Enumerate = unsafe extern "system" fn(
        isize,
        *const Guid,
        *const Guid,
        u32,
        u32,
        *mut u8,
        *mut u32,
    ) -> u32;
    type FriendlyName = unsafe extern "system" fn(
        isize,
        *const Guid,
        *const Guid,
        *const Guid,
        *mut u8,
        *mut u32,
    ) -> u32;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(name: *const u16, file: isize, flags: u32) -> isize;
        fn GetProcAddress(h_module: isize, lp_proc_name: *const u8) -> *const c_void;
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    fn powrprof_proc(name: &[u8]) -> Result<*const c_void, ResourceError> {
        unsafe {
            static MODULE: OnceLock<isize> = OnceLock::new();
            let hmod = *MODULE.get_or_init(|| {
                const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;
                LoadLibraryExW(
                    crate::wide("powrprof.dll").as_ptr(),
                    0,
                    LOAD_LIBRARY_SEARCH_SYSTEM32,
                )
            });
            if hmod == 0 {
                return Err(ResourceError::Failed("powrprof.dll indisponível".into()));
            }
            let ptr = GetProcAddress(hmod, name.as_ptr());
            if ptr.is_null() {
                Err(ResourceError::Failed("símbolo powrprof ausente".into()))
            } else {
                Ok(ptr)
            }
        }
    }

    fn format_guid(g: Guid) -> String {
        format!(
            "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            g.data1,
            g.data2,
            g.data3,
            g.data4[0],
            g.data4[1],
            g.data4[2],
            g.data4[3],
            g.data4[4],
            g.data4[5],
            g.data4[6],
            g.data4[7]
        )
    }

    fn parse_guid(text: &str) -> Result<Guid, ResourceError> {
        let clean = text.trim().trim_matches(|c| c == '{' || c == '}');
        let parts: Vec<&str> = clean.split('-').collect();
        if !clean.is_ascii() || parts.iter().map(|p| p.len()).ne([8, 4, 4, 4, 12]) {
            return Err(ResourceError::Failed(format!("GUID inválido: {text}")));
        }
        let d1 = u32::from_str_radix(parts[0], 16)
            .map_err(|_| ResourceError::Failed("GUID inválido".into()))?;
        let d2 = u16::from_str_radix(parts[1], 16)
            .map_err(|_| ResourceError::Failed("GUID inválido".into()))?;
        let d3 = u16::from_str_radix(parts[2], 16)
            .map_err(|_| ResourceError::Failed("GUID inválido".into()))?;
        let mut d4 = [0u8; 8];
        d4[0] = u8::from_str_radix(&parts[3][0..2], 16)
            .map_err(|_| ResourceError::Failed("GUID inválido".into()))?;
        d4[1] = u8::from_str_radix(&parts[3][2..4], 16)
            .map_err(|_| ResourceError::Failed("GUID inválido".into()))?;
        for i in 0..6 {
            d4[2 + i] = u8::from_str_radix(&parts[4][i * 2..i * 2 + 2], 16)
                .map_err(|_| ResourceError::Failed("GUID inválido".into()))?;
        }
        Ok(Guid {
            data1: d1,
            data2: d2,
            data3: d3,
            data4: d4,
        })
    }

    #[derive(Debug, Default)]
    pub struct WinPowerPlanAdapter;

    impl WinPowerPlanAdapter {
        pub fn installed_plans(&self) -> Result<Vec<PowerPlanInfo>, ResourceError> {
            const ACCESS_SCHEME: u32 = 16;
            const ERROR_NO_MORE_ITEMS: u32 = 259;
            // SAFETY: o módulo permanece carregado. As assinaturas e tamanhos em bytes
            // correspondem a powrprof.h. As consultas não ativam planos.
            let enumerate: Enumerate =
                unsafe { std::mem::transmute(powrprof_proc(b"PowerEnumerate\0")?) };
            let read: FriendlyName =
                unsafe { std::mem::transmute(powrprof_proc(b"PowerReadFriendlyName\0")?) };
            let mut plans = Vec::new();
            loop {
                let mut guid = Guid::default();
                let mut bytes = size_of::<Guid>() as u32;
                let status = unsafe {
                    enumerate(
                        0,
                        null(),
                        null(),
                        ACCESS_SCHEME,
                        plans.len() as u32,
                        std::ptr::addr_of_mut!(guid).cast(),
                        &mut bytes,
                    )
                };
                if status == ERROR_NO_MORE_ITEMS {
                    break;
                }
                if status != 0 || bytes as usize != size_of::<Guid>() {
                    return Err(ResourceError::Failed(format!("PowerEnumerate={status}")));
                }
                let id = format_guid(guid);
                let mut n = 0;
                let status = unsafe { read(0, &guid, null(), null(), null_mut(), &mut n) };
                let mut name = String::new();
                if matches!(status, 0 | 234) && (2..=65536).contains(&n) && n % 2 == 0 {
                    let mut buf = vec![0u16; n as usize / 2];
                    if unsafe { read(0, &guid, null(), null(), buf.as_mut_ptr().cast(), &mut n) }
                        == 0
                    {
                        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                        name = String::from_utf16_lossy(&buf[..end]).trim().to_owned();
                    }
                }
                if name.is_empty() {
                    name = format!("Plano {}", &id[..8]);
                }
                plans.push(PowerPlanInfo { guid: id, name });
            }
            Ok(plans)
        }
    }

    impl PowerPlanAdapter for WinPowerPlanAdapter {
        fn read_active_plan(&self) -> Result<String, ResourceError> {
            unsafe {
                let func: PowerGetActiveSchemeFn =
                    std::mem::transmute(powrprof_proc(b"PowerGetActiveScheme\0")?);
                let mut ptr: *mut Guid = null_mut();
                let rc = func(0, &mut ptr);
                if rc != 0 || ptr.is_null() {
                    return Err(ResourceError::Failed(format!("PowerGetActiveScheme={rc}")));
                }
                let guid = *ptr;
                LocalFree(ptr.cast());
                Ok(format_guid(guid))
            }
        }

        fn apply_plan(&mut self, guid_str: &str) -> Result<(), ResourceError> {
            let guid = parse_guid(guid_str)?;
            unsafe {
                let func: PowerSetActiveSchemeFn =
                    std::mem::transmute(powrprof_proc(b"PowerSetActiveScheme\0")?);
                let rc = func(0, &guid);
                if rc != 0 {
                    return Err(ResourceError::Failed(format!("PowerSetActiveScheme={rc}")));
                }
            }
            Ok(())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn lists_installed_schemes_without_activation() {
            let plans = WinPowerPlanAdapter.installed_plans().unwrap();
            assert!(!plans.is_empty());
            for plan in plans {
                assert!(!plan.name.is_empty() && parse_guid(&plan.guid).is_ok());
            }
        }

        #[test]
        fn reads_active_power_plan_guid_readonly() {
            let adapter = WinPowerPlanAdapter;
            let guid = adapter.read_active_plan().unwrap();
            assert_eq!(guid.len(), 36);
            assert!(parse_guid(&guid).is_ok());
        }
    }
}

#[cfg(windows)]
pub use imp::WinPowerPlanAdapter;
