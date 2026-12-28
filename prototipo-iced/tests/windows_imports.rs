//! Auditoria estática de distribuição do executável recém-compilado, sem iniciar o app.
#![cfg(all(windows, target_arch = "x86_64"))]
use std::collections::BTreeSet;

fn parse_pe_imported_dlls(bytes: &[u8]) -> Result<BTreeSet<String>, &'static str> {
    let u16_at = |p: usize| {
        bytes
            .get(p..p + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]) as usize)
            .ok_or("PE truncado")
    };
    let u32_at = |p: usize| {
        bytes
            .get(p..p + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .ok_or("PE truncado")
    };
    let pe = u32_at(0x3c)?;
    let opt = pe + 24;
    let opt_len = u16_at(pe + 20)?;
    if !bytes.starts_with(b"MZ")
        || bytes.get(pe..pe + 4) != Some(b"PE\0\0")
        || u16_at(pe + 4)? != 0x8664
        || u16_at(opt)? != 0x20b
        || opt_len < 128
    {
        return Err("esperado PE32+ x64");
    }
    let section_count = u16_at(pe + 6)?;
    let table = opt + opt_len;
    let resolve = |rva: usize| -> Result<&[u8], &'static str> {
        for i in 0..section_count {
            let header = table + i * 40;
            let size = u32_at(header + 16)?;
            let start = u32_at(header + 20)?;
            if let Some(delta) = rva.checked_sub(u32_at(header + 12)?)
                && delta < size
            {
                return bytes
                    .get(start + delta..start + size)
                    .ok_or("seção ausente");
            }
        }
        Err("RVA fora das seções")
    };
    let mut out = BTreeSet::new();
    for (idx, stride, name_at) in [(1, 20, 12), (13, 32, 4)] {
        if idx >= u32_at(opt + 108)? {
            continue;
        }
        let offset = 112 + idx * 8;
        if offset + 8 > opt_len {
            return Err("diretório truncado");
        }
        let rva = u32_at(opt + offset)?;
        let size = u32_at(opt + offset + 4)?;
        if rva == 0 && size == 0 {
            continue;
        }
        let entries = resolve(rva)?.get(..size).ok_or("tabela truncada")?;
        let mut terminated = false;
        for entry in entries.chunks_exact(stride) {
            if entry.iter().all(|&v| v == 0) {
                terminated = true;
                break;
            }
            if idx == 13 && entry[0] & 1 == 0 {
                return Err("formato de importação adiada desconhecido");
            }
            let location = u32::from_le_bytes(entry[name_at..name_at + 4].try_into().unwrap());
            let raw = resolve(location as usize)?;
            let end = raw
                .iter()
                .position(|&c| c == 0)
                .ok_or("nome de DLL incompleto")?;
            let dll = std::str::from_utf8(&raw[..end]).map_err(|_| "nome inválido")?;
            out.insert(dll.to_ascii_lowercase());
        }
        if !terminated {
            return Err("tabela incompleta");
        }
    }
    if out.is_empty() {
        return Err("nenhuma DLL identificada");
    }
    Ok(out)
}

fn validate_clean_windows_imports(dlls: &BTreeSet<String>) -> Result<(), Vec<String>> {
    const SYSTEM: &[&str] = &[
        "advapi32.dll",
        "bcrypt.dll",
        "bcryptprimitives.dll",
        "comctl32.dll",
        "comdlg32.dll",
        "dwmapi.dll",
        "gdi32.dll",
        "imm32.dll",
        "kernel32.dll",
        "msvcrt.dll",
        "ntdll.dll",
        "ole32.dll",
        "oleaut32.dll",
        "powrprof.dll",
        "rpcrt4.dll",
        "shell32.dll",
        "shlwapi.dll",
        "user32.dll",
        "userenv.dll",
        "uxtheme.dll",
        "winmm.dll",
        "ws2_32.dll",
    ];
    let rejected: Vec<_> = dlls
        .iter()
        .filter(|s| {
            !SYSTEM.contains(&s.as_str())
                && !(s.starts_with("api-ms-win-")
                    && s.ends_with(".dll")
                    && !s.contains(['/', '\\']))
        })
        .cloned()
        .collect();
    if rejected.is_empty() {
        Ok(())
    } else {
        Err(rejected)
    }
}

#[test]
fn release_imports_only_windows_libraries() {
    let bytes = std::fs::read(env!("CARGO_BIN_EXE_coreshift-preview")).unwrap();
    let dlls = parse_pe_imported_dlls(&bytes).unwrap();
    println!("DLLs importadas: {dlls:?}");
    validate_clean_windows_imports(&dlls).unwrap();
}

#[test]
fn rejects_external_runtimes_and_truncated_files() {
    assert!(parse_pe_imported_dlls(b"MZ").is_err());
    for dll in [
        "libgcc_s_seh-1.dll",
        "libstdc++-6.dll",
        "libwinpthread-1.dll",
        "vcruntime140.dll",
    ] {
        assert!(validate_clean_windows_imports(&BTreeSet::from([dll.to_owned()])).is_err());
    }
}
