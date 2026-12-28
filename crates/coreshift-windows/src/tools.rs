//! Utilitários Windows reais: seletor de .exe nativo, benchmark DNS UDP real e WinGet sem janela de console.
use coreshift_core::{
    network::{BenchmarkSample, build_dns_query_packet},
    updates::{WingetInventory, parse_winget_upgrade_output},
};
use std::{
    net::UdpSocket,
    process::Command,
    time::{Duration, Instant},
};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Abre o diálogo nativo do Windows para selecionar um arquivo `.exe`.
#[cfg(windows)]
pub fn pick_executable_dialog() -> Option<String> {
    use crate::wide;
    use std::ffi::c_void;

    #[repr(C)]
    struct OpenFileNameW {
        l_struct_size: u32,
        hwnd_owner: isize,
        h_instance: isize,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_cust_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: isize,
        lpfn_hook: isize,
        lp_template_name: *const u16,
        pv_reserved: *mut c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }

    type GetOpenFileNameWFn = unsafe extern "system" fn(*mut OpenFileNameW) -> i32;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(lp_lib_file_name: *const u16) -> isize;
        fn GetProcAddress(h_module: isize, lp_proc_name: *const u8) -> *const c_void;
    }

    const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
    const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
    const OFN_NOCHANGEDIR: u32 = 0x0000_0008;

    unsafe {
        let lib = wide("comdlg32.dll");
        let hmod = LoadLibraryW(lib.as_ptr());
        if hmod == 0 {
            return None;
        }
        let ptr = GetProcAddress(hmod, b"GetOpenFileNameW\0".as_ptr());
        if ptr.is_null() {
            return None;
        }
        let get_open_file_name: GetOpenFileNameWFn = std::mem::transmute(ptr);

        let mut filter: Vec<u16> = "Executáveis (*.exe)\0*.exe\0Todos os arquivos (*.*)\0*.*\0\0"
            .encode_utf16()
            .collect();
        let title = wide("Selecionar executável do jogo");
        let mut file_buf = vec![0u16; 1024];

        let mut ofn: OpenFileNameW = std::mem::zeroed();
        ofn.l_struct_size = std::mem::size_of::<OpenFileNameW>() as u32;
        ofn.lpstr_filter = filter.as_mut_ptr();
        ofn.n_filter_index = 1;
        ofn.lpstr_file = file_buf.as_mut_ptr();
        ofn.n_max_file = file_buf.len() as u32;
        ofn.lpstr_title = title.as_ptr();
        ofn.flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

        if get_open_file_name(&mut ofn) != 0 {
            let len = file_buf
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(file_buf.len());
            let path = String::from_utf16_lossy(&file_buf[..len]);
            if path.is_empty() { None } else { Some(path) }
        } else {
            None
        }
    }
}

#[cfg(not(windows))]
pub fn pick_executable_dialog() -> Option<String> {
    None
}

/// Mede tempo real de resolução DNS via consultas UDP na porta 53 (aquecimento + 5 amostras).
pub fn benchmark_dns_servers(servers: &[(&str, &str)]) -> Vec<BenchmarkSample> {
    let domains = [
        "www.microsoft.com",
        "one.one.one.one",
        "store.steampowered.com",
        "www.cloudflare.com",
        "dns.google",
    ];
    let mut results = Vec::with_capacity(servers.len());
    for (label, ip) in servers {
        let mut latencies = Vec::new();
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            let _ = sock.set_read_timeout(Some(Duration::from_millis(1500)));
            let _ = sock.set_write_timeout(Some(Duration::from_millis(1500)));
            let addr = format!("{ip}:53");
            let mut buf = [0u8; 512];

            // Aquecimento (descartado).
            let warm = build_dns_query_packet("one.one.one.one", 0x0A01);
            let _ = sock.send_to(&warm, &addr);
            let _ = sock.recv_from(&mut buf);

            for (idx, domain) in domains.iter().enumerate() {
                let tx_id = 0x1000u16 + idx as u16;
                let pkt = build_dns_query_packet(domain, tx_id);
                let start = Instant::now();
                if sock.send_to(&pkt, &addr).is_ok()
                    && let Ok((n, _)) = sock.recv_from(&mut buf)
                    && n >= 2
                    && u16::from_be_bytes([buf[0], buf[1]]) == tx_id
                {
                    latencies.push(start.elapsed().as_millis().max(1) as u32);
                }
            }
        }
        results.push(BenchmarkSample {
            server: (*label).to_string(),
            latencies_ms: latencies,
        });
    }
    results
}

/// Executa `winget upgrade` real sem abrir console e interpreta a tabela com segurança.
pub fn query_winget_upgrades() -> Result<WingetInventory, String> {
    let mut cmd = Command::new("winget");
    cmd.args([
        "upgrade",
        "--disable-interactivity",
        "--accept-source-agreements",
    ]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd
        .output()
        .map_err(|e| format!("WinGet indisponível neste computador: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        let code = out.status.code().unwrap_or(-1);
        let lower_out = stdout.to_ascii_lowercase();
        let benign_empty = matches!(code, -1978335212 | -1978335189)
            || lower_out.contains("no installed package found matching input criteria")
            || lower_out.contains("nenhum pacote instalado encontrado")
            || lower_out.contains("no applicable upgrade found")
            || lower_out.contains("nenhuma atualização aplicável");
        if benign_empty {
            return Ok(WingetInventory::Empty);
        }
        let detail = stderr.trim();
        let detail = if detail.is_empty() {
            stdout.trim()
        } else {
            detail
        };
        return Err(if detail.is_empty() {
            format!("Falha ao consultar WinGet (código {code}).")
        } else {
            format!("Falha ao consultar WinGet (código {code}): {detail}")
        });
    }
    Ok(parse_winget_upgrade_output(&stdout))
}

/// Atualiza um pacote específico via WinGet por ID exato (sem interação).
pub fn upgrade_winget_package(id: &str) -> Result<String, String> {
    let mut cmd = Command::new("winget");
    cmd.args([
        "upgrade",
        "--id",
        id,
        "--exact",
        "--disable-interactivity",
        "--accept-source-agreements",
        "--accept-package-agreements",
    ]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd
        .output()
        .map_err(|e| format!("Falha ao iniciar WinGet: {e}"))?;
    if out.status.success() {
        Ok(format!("{id} atualizado."))
    } else {
        let code = out.status.code().unwrap_or(-1);
        Err(format!("WinGet retornou código {code} para {id}."))
    }
}

/// Consulta o adaptador de rede físico conectado principal e seu DNS atual via PowerShell somente-leitura.
pub fn read_primary_network_info() -> (String, String) {
    let mut cmd = Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-Command",
        "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; $a = Get-NetAdapter | Where-Object { $_.Status -eq 'Up' -and $_.InterfaceDescription -notmatch 'Hyper-V|WSL|Virtual|Loopback' -and $_.Name -notmatch '^vEthernet' } | Sort-Object -Property HardwareInterface -Descending | Select-Object -First 1; if (-not $a) { $a = Get-NetAdapter | Where-Object Status -eq 'Up' | Select-Object -First 1 }; if ($a) { $d = (Get-DnsClientServerAddress -InterfaceIndex $a.ifIndex -AddressFamily IPv4).ServerAddresses -join ', '; \"$($a.Name)|$d\" }",
    ]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    if let Ok(out) = cmd.output()
        && out.status.success()
    {
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if let Some((name, dns)) = text.split_once('|') {
            let clean_name = name.trim();
            let clean_dns = dns.trim();
            return (
                if clean_name.is_empty() {
                    "Ethernet".into()
                } else {
                    clean_name.to_string()
                },
                if clean_dns.is_empty() {
                    "Automático".into()
                } else {
                    clean_dns.to_string()
                },
            );
        }
    }
    ("Ethernet".into(), "Automático".into())
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PreviousDns {
    Dhcp,
    Static(Vec<String>),
}

fn read_adapter_ipv4_dns_backup(adapter_name: &str) -> Option<PreviousDns> {
    let mut cmd = Command::new("netsh");
    cmd.args(["interface", "ipv4", "show", "dnsservers", adapter_name]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let lower = text.to_ascii_lowercase();
    if lower.contains("dhcp") {
        return Some(PreviousDns::Dhcp);
    }
    let ips: Vec<String> = text
        .split_whitespace()
        .filter(|tok| tok.parse::<std::net::Ipv4Addr>().is_ok())
        .map(str::to_owned)
        .collect();
    if ips.is_empty() {
        Some(PreviousDns::Dhcp)
    } else {
        Some(PreviousDns::Static(ips))
    }
}

/// Aplica DNS IPv4 via `netsh` com rollback automático em caso de falha parcial.
pub fn apply_ipv4_dns(adapter_name: &str, servers: Option<&[&str]>) -> Result<(), String> {
    let run_netsh = |args: &[&str]| -> Result<(), String> {
        let mut cmd = Command::new("netsh");
        cmd.args(args);
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let out = cmd.output().map_err(|e| format!("netsh falhou: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if msg.is_empty() {
                Err("Alterar DNS exige executar o CoreShift como administrador.".into())
            } else {
                Err(msg)
            }
        }
    };

    let rollback = |previous: Option<PreviousDns>| {
        match previous {
            Some(PreviousDns::Dhcp) => {
                let _ = run_netsh(&[
                    "interface",
                    "ipv4",
                    "set",
                    "dnsservers",
                    adapter_name,
                    "dhcp",
                ]);
            }
            Some(PreviousDns::Static(ips)) => {
                if let Some((first, rest)) = ips.split_first() {
                    if run_netsh(&[
                        "interface",
                        "ipv4",
                        "set",
                        "dnsservers",
                        adapter_name,
                        "static",
                        first,
                        "primary",
                        "no",
                    ])
                    .is_ok()
                    {
                        for (idx, srv) in rest.iter().enumerate() {
                            let index = format!("index={}", idx + 2);
                            let _ = run_netsh(&[
                                "interface",
                                "ipv4",
                                "add",
                                "dnsservers",
                                adapter_name,
                                srv,
                                &index,
                            ]);
                        }
                    }
                }
            }
            None => {}
        }
    };

    match servers {
        None => run_netsh(&[
            "interface",
            "ipv4",
            "set",
            "dnsservers",
            adapter_name,
            "dhcp",
        ]),
        Some(list) => {
            let Some((first, rest)) = list.split_first() else {
                return Err("Nenhum servidor informado.".into());
            };
            let previous = read_adapter_ipv4_dns_backup(adapter_name);
            run_netsh(&[
                "interface",
                "ipv4",
                "set",
                "dnsservers",
                adapter_name,
                "static",
                first,
                "primary",
                "no",
            ])?;
            for (idx, srv) in rest.iter().enumerate() {
                let index = format!("index={}", idx + 2);
                if let Err(err) = run_netsh(&[
                    "interface",
                    "ipv4",
                    "add",
                    "dnsservers",
                    adapter_name,
                    srv,
                    &index,
                ]) {
                    rollback(previous);
                    return Err(format!(
                        "{err} (configuração anterior do adaptador restaurada)"
                    ));
                }
            }
            Ok(())
        }
    }
}
