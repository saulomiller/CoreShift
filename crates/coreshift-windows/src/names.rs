//! Associação entre a saída GDI e o nome do monitor informado pelo EDID via DisplayConfig.
use std::{collections::HashMap, ptr::null_mut};

#[derive(Clone, Copy, Default)]
#[repr(C)]
struct Endpoint {
    adapter: [u32; 2], // LUID
    id: u32,
}

#[derive(Default, Clone, Copy)]
#[repr(C)]
struct PathInfo {
    source: Endpoint,
    source_mode: u32,
    source_status: u32,
    target: Endpoint,
    target_mode: u32,
    technology: u32,
    rotation: u32,
    scaling: u32,
    refresh: [u32; 2],
    scan: u32,
    available: i32,
    target_status: u32,
    flags: u32,
}

#[repr(C)]
struct Header {
    kind: u32,
    size: u32,
    endpoint: Endpoint,
}

#[repr(C)]
struct Source {
    header: Header,
    gdi: [u16; 32],
}
#[repr(C)]
struct Target {
    header: Header,
    flags: u32,
    technology: u32,
    manufacturer: u16,
    product: u16,
    connector: u32,
    name: [u16; 64],
    path: [u16; 128],
}

// O conteúdo de DISPLAYCONFIG_MODE_INFO é exigido pelo Windows mas não é consultado.
#[repr(C, align(8))]
#[derive(Clone, Copy)]
struct Mode([u8; 64]);

const _: () = {
    assert!(size_of::<PathInfo>() == 72);
    assert!(size_of::<Source>() == 84);
    assert!(size_of::<Target>() == 420);
};

#[link(name = "user32")]
unsafe extern "system" {
    fn GetDisplayConfigBufferSizes(flags: u32, paths: *mut u32, modes: *mut u32) -> i32;
    fn QueryDisplayConfig(
        flags: u32,
        paths: *mut u32,
        path_info: *mut PathInfo,
        modes: *mut u32,
        mode_info: *mut Mode,
        topology: *mut u32,
    ) -> i32;
    fn DisplayConfigGetDeviceInfo(packet: *mut Header) -> i32;
}

fn read_name(text: &[u16]) -> String {
    String::from_utf16_lossy(&text[..text.iter().position(|&v| v == 0).unwrap_or(text.len())])
}

pub(crate) fn active_names() -> HashMap<String, String> {
    const ACTIVE: u32 = 2;
    const INSUFFICIENT_BUFFER: i32 = 122;
    let mut names = HashMap::new();
    for _ in 0..3 {
        let (mut np, mut nm) = (0, 0);
        // SAFETY: os tamanhos vêm da consulta com as mesmas flags. A API informa
        // insuficiência de espaço quando a topologia muda entre as duas chamadas.
        if unsafe { GetDisplayConfigBufferSizes(ACTIVE, &mut np, &mut nm) } != 0
            || np == 0
            || nm == 0
        {
            break;
        }
        let mut paths = vec![PathInfo::default(); np as usize];
        let mut modes = vec![Mode([0; 64]); nm as usize];
        match unsafe {
            QueryDisplayConfig(
                ACTIVE,
                &mut np,
                paths.as_mut_ptr(),
                &mut nm,
                modes.as_mut_ptr(),
                null_mut(),
            )
        } {
            INSUFFICIENT_BUFFER => continue,
            0 => {}
            _ => break,
        }
        for path in paths.iter().take(np as usize) {
            let mut source = Source {
                header: Header {
                    kind: 1,
                    size: size_of::<Source>() as u32,
                    endpoint: path.source,
                },
                gdi: [0; 32],
            };
            // SAFETY: Target contém somente inteiros e arrays de inteiros.
            let mut target: Target = unsafe { std::mem::zeroed() };
            target.header = Header {
                kind: 2,
                size: size_of::<Target>() as u32,
                endpoint: path.target,
            };
            // SAFETY: o cabeçalho vem primeiro em ambos os pacotes repr(C).
            if unsafe { DisplayConfigGetDeviceInfo(std::ptr::addr_of_mut!(source).cast()) } != 0
                || unsafe { DisplayConfigGetDeviceInfo(std::ptr::addr_of_mut!(target).cast()) } != 0
                || target.flags & 1 == 0
            {
                continue;
            }
            let name = super::display::clean_monitor_friendly_name(&read_name(&target.name));
            if !name.is_empty() {
                names.entry(read_name(&source.gdi)).or_insert(name);
            }
        }
        break;
    }
    names
}
