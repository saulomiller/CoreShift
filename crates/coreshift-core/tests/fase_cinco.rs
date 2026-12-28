//! Testes da Fase 5: Redes (DNS IPv4/IPv6 + benchmark) e Atualizações (WinGet + shutdown não-bloqueante).
use coreshift_core::{
    network::{
        AddressFamily, BenchmarkSample, DnsAdapter, DnsConfig, DnsError, NetworkDnsCoordinator,
        build_dns_query_packet, pick_fastest_server,
    },
    updates::{ShutdownCoordinator, WingetInventory, parse_winget_upgrade_output},
};
use std::collections::HashMap;

#[derive(Default)]
struct FakeDns {
    configs: HashMap<(String, AddressFamily), DnsConfig>,
    writes: usize,
    deny_elevation: bool,
}

impl DnsAdapter for FakeDns {
    fn read_dns(&self, adapter_guid: &str, family: AddressFamily) -> Result<DnsConfig, DnsError> {
        Ok(self
            .configs
            .get(&(adapter_guid.to_string(), family))
            .cloned()
            .unwrap_or(DnsConfig::Automatic))
    }

    fn apply_dns(
        &mut self,
        adapter_guid: &str,
        family: AddressFamily,
        config: &DnsConfig,
    ) -> Result<(), DnsError> {
        if self.deny_elevation {
            return Err(DnsError::ElevationDenied);
        }
        self.writes += 1;
        self.configs
            .insert((adapter_guid.to_string(), family), config.clone());
        Ok(())
    }
}

#[test]
fn dns_valida_ipv4_ipv6_preserva_backup_e_trata_uac_negado() {
    let mut dns = FakeDns::default();
    let mut coord = NetworkDnsCoordinator::new();
    let guid = "{11111111-2222-3333-4444-555555555555}";

    // Rejeita endereço de família trocada.
    let bad = DnsConfig::Manual(vec!["2606:4700:4700::1111".into()]);
    assert!(matches!(
        coord.apply(guid, AddressFamily::Ipv4, &bad, &mut dns),
        Err(DnsError::InvalidAddress(_))
    ));
    assert_eq!(dns.writes, 0);

    // UAC negado não deixa backup órfão.
    dns.deny_elevation = true;
    let cf_v4 = DnsConfig::Manual(vec!["1.1.1.1".into(), "1.0.0.1".into()]);
    assert_eq!(
        coord.apply(guid, AddressFamily::Ipv4, &cf_v4, &mut dns),
        Err(DnsError::ElevationDenied)
    );
    assert!(!coord.has_backup(guid, AddressFamily::Ipv4));

    // Aplicação bem-sucedida salva backup; repetir mesmo DNS dispensa escrita.
    dns.deny_elevation = false;
    assert_eq!(
        coord.apply(guid, AddressFamily::Ipv4, &cf_v4, &mut dns),
        Ok(true)
    );
    assert!(coord.has_backup(guid, AddressFamily::Ipv4));
    assert_eq!(
        coord.apply(guid, AddressFamily::Ipv4, &cf_v4, &mut dns),
        Ok(false)
    );
    assert_eq!(dns.writes, 1);

    // IPv6 é independente de IPv4.
    let cf_v6 = DnsConfig::Manual(vec!["2606:4700:4700::1111".into()]);
    assert_eq!(
        coord.apply(guid, AddressFamily::Ipv6, &cf_v6, &mut dns),
        Ok(true)
    );
    assert_eq!(dns.writes, 2);

    // Restaurar IPv4 devolve Automático e consome backup.
    coord.restore(guid, AddressFamily::Ipv4, &mut dns).unwrap();
    assert!(!coord.has_backup(guid, AddressFamily::Ipv4));
    assert!(coord.has_backup(guid, AddressFamily::Ipv6));
}

#[test]
fn benchmark_dns_exige_5_respostas_validas_e_constroi_pacote_rfc1035() {
    let pkt = build_dns_query_packet("one.one.one.one", 0x1234);
    assert_eq!(&pkt[0..2], &[0x12, 0x34]);
    assert!(pkt.len() > 20);

    let samples = vec![
        // Apenas 4 amostras -> inelegível mesmo sendo mais rápido
        BenchmarkSample {
            server: "1.1.1.1".into(),
            latencies_ms: vec![8, 9, 9, 10],
        },
        // 5 amostras -> elegível, mediana 19 ms
        BenchmarkSample {
            server: "8.8.8.8".into(),
            latencies_ms: vec![25, 18, 19, 21, 17],
        },
        // 5 amostras -> elegível, mediana 14 ms (vencedor)
        BenchmarkSample {
            server: "9.9.9.9".into(),
            latencies_ms: vec![16, 12, 14, 15, 13],
        },
    ];
    assert_eq!(pick_fastest_server(&samples), Some(("9.9.9.9", 14)));
}

#[test]
fn winget_parser_aceita_saida_valida_e_rejeita_ids_truncados() {
    let ok_out = "\
Nome           Id                     Versão    Disponível  Origem
------------------------------------------------------------------
App Modelo     Exemplo.EditorTesteX   10.0.1    10.0.2      winget
Arquivo        Exemplo.Arquivo        1.0.0001  1.0.0002    winget
2 atualizações disponíveis.
";
    match parse_winget_upgrade_output(ok_out) {
        WingetInventory::Available(list) => {
            assert_eq!(list.len(), 2);
            assert_eq!(list[0].id, "Exemplo.EditorTesteX");
            assert_eq!(list[1].id, "Exemplo.Arquivo");
        }
        other => panic!("esperava lista válida, obteve {other:?}"),
    }

    let truncated = "\
Name           Id                 Version   Available  Source
-------------------------------------------------------------
Some App       Vendor.VeryLong…   1.0       2.0        winget
";
    assert!(matches!(
        parse_winget_upgrade_output(truncated),
        WingetInventory::IncompatibleOutput(_)
    ));

    // Dados fictícios com apenas um espaço entre colunas.
    let single_space = "\
Name                                Id                              Version            Available            Source
-------------------------------------------------------------------------------------------------------------------
Monitor Exemplo 2.3.4               Exemplo.SoftwareMonitorDeDiscos 2.3.4              2.3.5                winget
Chat de Exemplo                     Exemplo.Conecta                 10000.100.1000.100 10001.1000.1000.1000 winget
Editor de Texto Ficticio (Usuario)  Exemplo.EditorTextoDesktop      1.000.1            1.000.2              winget
3 upgrades available.
1 package(s) have version numbers that cannot be determined. Use --include-unknown to see all results.
";
    match parse_winget_upgrade_output(single_space) {
        WingetInventory::Available(list) => {
            assert_eq!(list.len(), 3);
            assert_eq!(list[0].id, "Exemplo.SoftwareMonitorDeDiscos");
            assert_eq!(list[0].installed_version, "2.3.4");
            assert_eq!(list[0].available_version, "2.3.5");
            assert_eq!(list[1].id, "Exemplo.Conecta");
            assert_eq!(list[2].id, "Exemplo.EditorTextoDesktop");
        }
        other => panic!("esperava 3 pacotes válidos, obteve {other:?}"),
    }

    // Rodapé em português quebrado em duas linhas e versão fora da coluna prevista.
    let pt_br_wrapped_footer = "\
Nome                     Id                              Versão   Disponível Origem
------------------------------------------------------------------------------------
Monitor Exemplo 2.3.4    Exemplo.SoftwareMonitorDeDiscos 2.3.4   2.3.5      winget
1 atualização disponível.
Os seguintes pacotes têm números de versão que não podem ser determinado
s. Use --include-unknown para ver todos os resultados.
";
    match parse_winget_upgrade_output(pt_br_wrapped_footer) {
        WingetInventory::Available(list) => {
            assert_eq!(list.len(), 1);
            assert_eq!(list[0].id, "Exemplo.SoftwareMonitorDeDiscos");
            assert_eq!(list[0].installed_version, "2.3.4");
            assert_eq!(list[0].available_version, "2.3.5");
        }
        other => panic!("esperava 1 pacote ignorando rodapé pt-BR, obteve {other:?}"),
    }
}

#[test]
fn encerramento_libera_desktop_imediatamente_mesmo_com_instalador_ativo() {
    let mut shutdown = ShutdownCoordinator::new();
    shutdown.installer_running = true;
    let mut video_restored = false;
    shutdown.begin_shutdown(|| video_restored = true);

    assert!(video_restored);
    assert!(shutdown.desktop_released);
    assert!(!shutdown.accepting_new_operations);
    assert!(!shutdown.installer_killed);
}
