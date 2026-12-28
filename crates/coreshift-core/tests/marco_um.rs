//! Testes de aceitação do monitoramento, da troca de vídeo e da recuperação do desktop.
use coreshift_core::{
    profiles::{
        DisplayMode, GameProfile, MonitorId, ProfileCatalog, ReturnPolicy, ScalingMode,
        VideoSettings,
    },
    recovery::{ConflictResolution, DisplayRecoveryRecord, InstanceId, RecoveryPhase},
    sessions::{CoordinatorEvent, DisplayError, SessionCoordinator},
    sim::{SimClock, SimDisplay, SimJournal, SimProcesses},
};

const CS2_EXE: &str = r"C:\Games\Counter-Strike 2\cs2.exe";
const DESKTOP_2560: DisplayMode = DisplayMode::new(2560, 1440, 200);
const GAME_1920: DisplayMode = DisplayMode::new(1920, 1440, 200);
const GAME_1440: DisplayMode = DisplayMode::new(1440, 1080, 200);
const THIRD_1920_1080: DisplayMode = DisplayMode::new(1920, 1080, 200);

fn monitor() -> MonitorId {
    MonitorId::new("DISPLAY1")
}

fn default_display() -> SimDisplay {
    let mut display = SimDisplay::default();
    display.add_monitor(
        monitor(),
        DESKTOP_2560,
        vec![DESKTOP_2560, GAME_1920, GAME_1440, THIRD_1920_1080],
    );
    display
}

fn cs2_catalog(target: DisplayMode, return_policy: ReturnPolicy) -> ProfileCatalog {
    let mut catalog = ProfileCatalog::new();
    let profile = GameProfile::new(
        "cs2",
        "Counter-Strike 2",
        CS2_EXE,
        VideoSettings {
            enabled: true,
            monitor: monitor(),
            target_mode: target,
            scaling: ScalingMode::Stretched,
            persist_during_session: false,
            return_policy,
        },
    )
    .unwrap();
    catalog.add(profile).unwrap();
    catalog
}

/// Cenário 1: Partida completa com 2 instâncias e múltiplos Alt+Tab (0 escritas redundantes).
#[test]
fn cenario_1_partida_duas_instancias_e_alt_tab_sem_escritas_redundantes() {
    let catalog = cs2_catalog(GAME_1920, ReturnPolicy::Automatic);
    let mut display = default_display();
    let mut procs = SimProcesses::default();
    let mut clock = SimClock::new(1_000);
    let mut coord = SessionCoordinator::new(SimJournal::default());

    // Monitoramento ligado, aguardando: 0 escritas.
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
    assert_eq!(display.write_count(), 0);

    // Abre a primeira instância: exatamente 1 escrita para 1920x1440@200Hz.
    procs.launch(CS2_EXE, 1001, 10_000);
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));
    assert_eq!(display.write_count(), 1);

    // Alt+Tab repetido para navegador e volta ao jogo: 0 escritas.
    for fg in [Some(9999), Some(1001), Some(8888), Some(1001), None] {
        procs.alt_tab(fg);
        clock.advance_ms(500);
        coord.poll(&catalog, &procs, &mut display, &clock);
    }
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));
    assert_eq!(display.write_count(), 1);

    // Abre segunda instância e fecha a primeira: 0 escritas.
    procs.launch(CS2_EXE, 1002, 20_000);
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    procs.close(1001, 10_000);
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));
    assert_eq!(display.write_count(), 1);
    assert!(coord.active_session().is_some());

    // Fecha a última instância: exatamente 1 escrita devolvendo 2560x1440@200Hz.
    procs.close(1002, 20_000);
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
    assert_eq!(display.write_count(), 2);
    assert!(coord.active_session().is_none());
    assert!(coord.journal().snapshot().is_none());
}

/// Cenário 2: Editar o perfil com duas instâncias e fechar uma preserva o snapshot da entrada.
#[test]
fn cenario_2_editar_perfil_com_duas_instancias_mantem_configuracao_da_entrada() {
    let mut catalog = cs2_catalog(GAME_1920, ReturnPolicy::Automatic);
    let mut display = default_display();
    let mut procs = SimProcesses::default();
    let mut clock = SimClock::new(1_000);
    let mut coord = SessionCoordinator::new(SimJournal::default());

    procs.launch(CS2_EXE, 2001, 10_000);
    procs.launch(CS2_EXE, 2002, 11_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));
    assert_eq!(display.write_count(), 1);

    // Edita o perfil no catálogo para 1440x1080 enquanto o jogo está rodando.
    let updated = GameProfile::new(
        "cs2",
        "Counter-Strike 2",
        CS2_EXE,
        VideoSettings {
            enabled: true,
            monitor: monitor(),
            target_mode: GAME_1440,
            scaling: ScalingMode::Stretched,
            persist_during_session: false,
            return_policy: ReturnPolicy::Automatic,
        },
    )
    .unwrap();
    catalog.update(updated).unwrap();

    // Fecha 1 instância: a restante permanece na sessão original sem alterar vídeo.
    procs.close(2001, 10_000);
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));
    assert_eq!(display.write_count(), 1);
    assert_eq!(
        coord.active_session().unwrap().applied_mode,
        Some(GAME_1920)
    );

    // Encerra tudo e abre segunda partida: agora vale 1440x1080.
    procs.close(2002, 11_000);
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));

    procs.launch(CS2_EXE, 2003, 30_000);
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1440));
}

/// Cenário 3: Substituição integral das instâncias (inclusive PID reutilizado) faz reinício rápido.
#[test]
fn cenario_3_reinicio_rapido_com_pid_reutilizado_preserva_retorno_sem_passar_pelo_desktop() {
    let mut catalog = cs2_catalog(GAME_1920, ReturnPolicy::Automatic);
    let mut display = default_display();
    let mut procs = SimProcesses::default();
    let mut clock = SimClock::new(1_000);
    let mut coord = SessionCoordinator::new(SimJournal::default());

    procs.launch(CS2_EXE, 3001, 10_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.write_count(), 1);
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));

    // Substituição total com o MESMO PID (3001), mas novo instante de criação -> mesmo modo: 0 escritas.
    procs.close_all();
    procs.launch(CS2_EXE, 3001, 25_000);
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.write_count(), 1);
    assert_eq!(
        coord.active_session().unwrap().return_target,
        Some(DESKTOP_2560)
    );

    // Agora edita o perfil para 1440x1080 e substitui a instância novamente: 1 escrita direta, sem passar pelo desktop.
    let updated = GameProfile::new(
        "cs2",
        "Counter-Strike 2",
        CS2_EXE,
        VideoSettings {
            enabled: true,
            monitor: monitor(),
            target_mode: GAME_1440,
            scaling: ScalingMode::Stretched,
            persist_during_session: false,
            return_policy: ReturnPolicy::Automatic,
        },
    )
    .unwrap();
    catalog.update(updated).unwrap();

    procs.close_all();
    procs.launch(CS2_EXE, 3001, 40_000);
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.write_count(), 2);
    assert_eq!(display.writes()[1].from, GAME_1920);
    assert_eq!(display.writes()[1].to, GAME_1440);
    assert_eq!(
        coord.active_session().unwrap().return_target,
        Some(DESKTOP_2560)
    );

    // Fecha de vez: devolve o primeiro desktop (2560x1440).
    procs.close_all();
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
    assert_eq!(display.write_count(), 3);
}

/// Cenário 4: Falhar ao guardar a recuperação impede qualquer escrita no monitor.
#[test]
fn cenario_4_falha_ao_guardar_recuperacao_bloqueia_alteracao_de_video() {
    let catalog = cs2_catalog(GAME_1920, ReturnPolicy::Automatic);
    let mut display = default_display();
    let mut procs = SimProcesses::default();
    let clock = SimClock::new(1_000);
    let mut journal = SimJournal::default();
    journal.fail_save = true;
    let mut coord = SessionCoordinator::new(journal);

    procs.launch(CS2_EXE, 4001, 10_000);
    coord.poll(&catalog, &procs, &mut display, &clock);

    assert_eq!(display.write_count(), 0);
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
    assert!(coord.active_session().is_none());
    assert!(
        coord
            .drain_events()
            .iter()
            .any(|e| matches!(e, CoordinatorEvent::JournalWriteFailed(_)))
    );
}

/// Cenário 5: Cair antes de aplicar, com retorno fixo diferente do modo anterior, preserva o modo encontrado.
#[test]
fn cenario_5_queda_antes_de_aplicar_nao_impoe_retorno_fixo() {
    let catalog = cs2_catalog(GAME_1920, ReturnPolicy::Explicit(THIRD_1920_1080));
    let mut display = default_display(); // Desktop permaneceu em 2560x1440 (troca não chegou a ocorrer)
    let procs = SimProcesses::default(); // Jogo já fechado

    let intent = DisplayRecoveryRecord {
        revision: 1,
        profile_id: "cs2".into(),
        instances: vec![InstanceId::new(CS2_EXE, 5001, 10_000)],
        monitor: monitor(),
        previous_mode: DESKTOP_2560,
        requested_mode: GAME_1920,
        return_target: THIRD_1920_1080,
        persistent_return_target: None,
        phase: RecoveryPhase::ApplyingIntent,
        observed_conflict_mode: None,
    };
    let mut coord = SessionCoordinator::new(SimJournal::with_record(intent));
    coord.reconcile_startup(&catalog, &procs, &mut display);

    assert_eq!(display.write_count(), 0);
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
    assert!(coord.journal().snapshot().is_none());
    assert!(coord.pending_conflict().is_none());
}

/// Cenário 6: Cair após aplicar e reabrir com o mesmo jogo e modo retoma sem escrita e restaura na saída.
#[test]
fn cenario_6_queda_apos_aplicar_com_jogo_aberto_retoma_sem_alternar_video() {
    let catalog = cs2_catalog(GAME_1920, ReturnPolicy::Automatic);
    let mut display = default_display();
    display.set_external_mode(&monitor(), GAME_1920);
    let mut procs = SimProcesses::default();
    procs.launch(CS2_EXE, 6001, 10_000);
    let clock = SimClock::new(5_000);

    let saved = DisplayRecoveryRecord {
        revision: 2,
        profile_id: "cs2".into(),
        instances: vec![InstanceId::new(CS2_EXE, 6001, 10_000)],
        monitor: monitor(),
        previous_mode: DESKTOP_2560,
        requested_mode: GAME_1920,
        return_target: DESKTOP_2560,
        persistent_return_target: None,
        phase: RecoveryPhase::ActiveSession,
        observed_conflict_mode: None,
    };
    let mut coord = SessionCoordinator::new(SimJournal::with_record(saved));
    coord.reconcile_startup(&catalog, &procs, &mut display);

    assert_eq!(display.write_count(), 0);
    assert!(coord.active_session().is_some());

    // Fecha a última instância: restaura exatamente 1 vez para 2560x1440.
    procs.close(6001, 10_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.write_count(), 1);
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
    assert!(coord.journal().snapshot().is_none());
}

/// Cenário 7: Cair após aplicar e reabrir com jogo fechado e modo aplicado ainda ativo restaura 1 vez.
#[test]
fn cenario_7_queda_apos_aplicar_com_jogo_fechado_restaura_uma_unica_vez() {
    let catalog = cs2_catalog(GAME_1920, ReturnPolicy::Automatic);
    let mut display = default_display();
    display.set_external_mode(&monitor(), GAME_1920);
    let procs = SimProcesses::default();

    let saved = DisplayRecoveryRecord {
        revision: 2,
        profile_id: "cs2".into(),
        instances: vec![InstanceId::new(CS2_EXE, 7001, 10_000)],
        monitor: monitor(),
        previous_mode: DESKTOP_2560,
        requested_mode: GAME_1920,
        return_target: DESKTOP_2560,
        persistent_return_target: None,
        phase: RecoveryPhase::ActiveSession,
        observed_conflict_mode: None,
    };
    let mut coord = SessionCoordinator::new(SimJournal::with_record(saved));
    coord.reconcile_startup(&catalog, &procs, &mut display);

    assert_eq!(display.write_count(), 1);
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
    assert!(coord.journal().snapshot().is_none());

    // Segunda reinicialização não repete escrita.
    let mut coord2 = SessionCoordinator::new(coord.journal().clone());
    coord2.reconcile_startup(&catalog, &procs, &mut display);
    assert_eq!(display.write_count(), 1);
}

/// Cenário 8: Cair após restaurar e antes de limpar a pendência confirma sem reescrever.
#[test]
fn cenario_8_queda_apos_restaurar_antes_de_limpar_conclui_sem_reescrever() {
    let catalog = cs2_catalog(GAME_1920, ReturnPolicy::Automatic);
    let mut display = default_display(); // Monitor já está em 2560x1440
    let procs = SimProcesses::default();

    let restoring = DisplayRecoveryRecord {
        revision: 3,
        profile_id: "cs2".into(),
        instances: Vec::new(),
        monitor: monitor(),
        previous_mode: DESKTOP_2560,
        requested_mode: GAME_1920,
        return_target: DESKTOP_2560,
        persistent_return_target: None,
        phase: RecoveryPhase::Restoring,
        observed_conflict_mode: None,
    };
    let mut coord = SessionCoordinator::new(SimJournal::with_record(restoring));
    coord.reconcile_startup(&catalog, &procs, &mut display);

    assert_eq!(display.write_count(), 0);
    assert!(coord.journal().snapshot().is_none());
}

/// Cenário 9: Terceiro modo encontrado após queda e saída do jogo gera conflito e aguarda escolha.
#[test]
fn cenario_9_terceiro_modo_gera_conflito_e_respeita_escolha_preservar_ou_restaurar() {
    let catalog = cs2_catalog(GAME_1920, ReturnPolicy::Automatic);
    let procs = SimProcesses::default();

    let saved = DisplayRecoveryRecord {
        revision: 2,
        profile_id: "cs2".into(),
        instances: vec![InstanceId::new(CS2_EXE, 9001, 10_000)],
        monitor: monitor(),
        previous_mode: DESKTOP_2560,
        requested_mode: GAME_1920,
        return_target: DESKTOP_2560,
        persistent_return_target: None,
        phase: RecoveryPhase::ActiveSession,
        observed_conflict_mode: None,
    };

    // Subcaso A: usuário escolhe Preservar modo atual -> 0 escritas e limpa pendência.
    let mut display_a = default_display();
    display_a.set_external_mode(&monitor(), THIRD_1920_1080);
    let mut coord_a = SessionCoordinator::new(SimJournal::with_record(saved.clone()));
    coord_a.reconcile_startup(&catalog, &procs, &mut display_a);
    assert_eq!(display_a.write_count(), 0);
    assert_eq!(
        coord_a.pending_conflict().unwrap().observed_mode,
        THIRD_1920_1080
    );
    coord_a
        .resolve_conflict(ConflictResolution::KeepCurrent, &mut display_a)
        .unwrap();
    assert_eq!(display_a.write_count(), 0);
    assert_eq!(display_a.active_mode(&monitor()), Some(THIRD_1920_1080));
    assert!(coord_a.pending_conflict().is_none());
    assert!(coord_a.journal().snapshot().is_none());

    // Subcaso B: usuário escolhe Restaurar alvo salvo -> 1 escrita confirmada e limpa pendência.
    let mut display_b = default_display();
    display_b.set_external_mode(&monitor(), THIRD_1920_1080);
    let mut coord_b = SessionCoordinator::new(SimJournal::with_record(saved));
    coord_b.reconcile_startup(&catalog, &procs, &mut display_b);
    assert_eq!(display_b.write_count(), 0);
    coord_b
        .resolve_conflict(ConflictResolution::RestoreSavedTarget, &mut display_b)
        .unwrap();
    assert_eq!(display_b.write_count(), 1);
    assert_eq!(display_b.active_mode(&monitor()), Some(DESKTOP_2560));
    assert!(coord_b.pending_conflict().is_none());
    assert!(coord_b.journal().snapshot().is_none());
}

/// Cenário 10: Alterar o desktop manualmente após retorno confirmado não sofre reversão e vira base da 2ª partida.
#[test]
fn cenario_10_alteracao_manual_pos_retorno_prevalece_e_vira_base_da_segunda_partida() {
    let catalog = cs2_catalog(GAME_1920, ReturnPolicy::Automatic);
    let mut display = default_display();
    let mut procs = SimProcesses::default();
    let mut clock = SimClock::new(1_000);
    let mut coord = SessionCoordinator::new(SimJournal::default());

    // Primeira partida: 2560x1440 -> 1920x1440 -> 2560x1440.
    procs.launch(CS2_EXE, 10001, 10_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    procs.close_all();
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
    assert_eq!(display.write_count(), 2);

    // Usuário muda o desktop manualmente para 1920x1080: CoreShift não deve escrever.
    display.set_external_mode(&monitor(), THIRD_1920_1080);
    for _ in 0..3 {
        clock.advance_ms(1_000);
        coord.poll(&catalog, &procs, &mut display, &clock);
    }
    assert_eq!(display.active_mode(&monitor()), Some(THIRD_1920_1080));
    assert_eq!(display.write_count(), 2);
    assert_eq!(coord.idle_mode(&monitor()), Some(THIRD_1920_1080));

    // Segunda partida: aplica 1920x1440 e ao fechar devolve o novo desktop (1920x1080).
    procs.launch(CS2_EXE, 10002, 50_000);
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));
    procs.close_all();
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(THIRD_1920_1080));
    assert_eq!(display.write_count(), 4);
}

/// Caso complementar: leitura inconclusiva de candidato vivo não encerra a sessão nem pisca a tela.
#[test]
fn leitura_inconclusiva_nao_encerra_sessao_ativa() {
    let catalog = cs2_catalog(GAME_1920, ReturnPolicy::Automatic);
    let mut display = default_display();
    let mut procs = SimProcesses::default();
    let clock = SimClock::new(1_000);
    let mut coord = SessionCoordinator::new(SimJournal::default());

    procs.launch(CS2_EXE, 11001, 10_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.write_count(), 1);

    // Simula falha transitória na leitura do executável vivo.
    procs.instances.clear();
    procs.inconclusive_profiles.push("cs2".into());
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert!(coord.active_session().is_some());
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));
    assert_eq!(display.write_count(), 1);
}

/// Caso complementar: falha transitória na restauração é tentada novamente no próximo ciclo.
#[test]
fn falha_transitoria_na_restauracao_tenta_novamente_e_confirma() {
    let catalog = cs2_catalog(GAME_1920, ReturnPolicy::Automatic);
    let mut display = default_display();
    let mut procs = SimProcesses::default();
    let mut clock = SimClock::new(1_000);
    let mut coord = SessionCoordinator::new(SimJournal::default());

    procs.launch(CS2_EXE, 12001, 10_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.write_count(), 1);

    // Primeira tentativa de restauração falha.
    display.fail_next_apply = Some(DisplayError::ApplyFailed("driver ocupado".into()));
    procs.close_all();
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));
    assert!(coord.journal().snapshot().is_some());

    // Próximo ciclo conclui a restauração e limpa o diário.
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
    assert!(coord.journal().snapshot().is_none());
}

/// Regressão de auditoria: pausar o monitoramento durante uma partida ativa restaura o desktop imediatamente.
#[test]
fn pausar_monitoramento_em_partida_ativa_restaura_desktop_imediatamente() {
    let catalog = cs2_catalog(GAME_1920, ReturnPolicy::Automatic);
    let mut display = default_display();
    let mut procs = SimProcesses::default();
    let clock = SimClock::new(1_000);
    let mut coord = SessionCoordinator::new(SimJournal::default());

    procs.launch(CS2_EXE, 13001, 10_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));

    coord.pause_and_release(&mut display);
    assert!(!coord.is_monitoring());
    assert!(coord.active_session().is_none());
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
    assert!(coord.journal().snapshot().is_none());
}

/// Regressão de auditoria: perfil cadastrado só pelo nome (`cs2.exe`) detecta caminho completo no Windows.
#[test]
fn perfil_apenas_com_nome_de_executavel_detecta_caminho_completo_windows() {
    let mut catalog = ProfileCatalog::new();
    let profile = GameProfile::new(
        "cs2-short",
        "Counter-Strike 2",
        "cs2.exe",
        VideoSettings {
            enabled: true,
            monitor: monitor(),
            target_mode: GAME_1920,
            scaling: ScalingMode::Stretched,
            persist_during_session: false,
            return_policy: ReturnPolicy::Automatic,
        },
    )
    .unwrap();
    catalog.add(profile).unwrap();

    let mut display = default_display();
    let mut procs = SimProcesses::default();
    let clock = SimClock::new(1_000);
    let mut coord = SessionCoordinator::new(SimJournal::default());

    procs.launch(
        r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe",
        14001,
        10_000,
    );
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert!(coord.active_session().is_some());
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));
}

/// Regressão real (Alt+Tab no CS2): se o jogo/Windows reverter a resolução durante a partida,
/// aguarda 800 ms de estabilidade e reaplica o modo do perfil respeitando o limite de 3x por minuto.
#[test]
fn divergencia_externa_no_alt_tab_reaplica_apos_estabilizacao_com_limite() {
    let catalog = cs2_catalog(GAME_1920, ReturnPolicy::Automatic);
    let mut display = default_display();
    let mut procs = SimProcesses::default();
    let mut clock = SimClock::new(1_000);
    let mut coord = SessionCoordinator::new(SimJournal::default());

    procs.launch(CS2_EXE, 15001, 10_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));
    assert_eq!(display.write_count(), 1);

    // CS2/Windows reverte o monitor para 2560x1440 durante Alt+Tab.
    display.set_external_mode(&monitor(), DESKTOP_2560);
    procs.alt_tab(Some(9999));

    // Primeira leitura registra início da divergência (ainda dentro dos 800 ms -> não escreve).
    clock.advance_ms(500);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.write_count(), 1);

    // Após 1000 ms (>= 800 ms), reaplica 1920x1440 e confirma!
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));
    assert_eq!(display.write_count(), 2);

    // Ao fechar o jogo, devolve 2560x1440 normalmente.
    procs.close_all();
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
    assert_eq!(display.write_count(), 3);
}

/// Preparar desktop antes de abrir o CS2: muda de 2560x1440 para 1920x1440 antes do processo nascer,
/// não sobrescreve o retorno automático durante a espera, adota a sessão com 0 escritas extras
/// quando `cs2.exe` abre e restaura 2560x1440 quando o jogo fecha.
#[test]
fn preparar_desktop_antes_da_abertura_transfere_retorno_original_sem_reescrever_video() {
    let catalog = cs2_catalog(GAME_1920, ReturnPolicy::Automatic);
    let profile = catalog.get("cs2").unwrap().clone();
    let mut display = default_display();
    let mut procs = SimProcesses::default();
    let mut clock = SimClock::new(1_000);
    let mut coord = SessionCoordinator::new(SimJournal::default());

    // Ciclo ocioso inicial registra 2560x1440.
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.write_count(), 0);

    // Usuário clica em "Preparar desktop" antes de abrir o CS2 pela Steam.
    let prep = coord
        .prepare_desktop(
            &profile,
            coreshift_core::sessions::PREPARE_TIMEOUT_MS,
            &mut display,
            &clock,
        )
        .unwrap();
    assert_eq!(prep.previous_mode, DESKTOP_2560);
    assert_eq!(prep.prepared_mode, GAME_1920);
    assert_eq!(prep.return_target, DESKTOP_2560);
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));
    assert_eq!(display.write_count(), 1);
    assert!(coord.journal().snapshot().is_some());

    // Passam-se 25 segundos aguardando a Steam iniciar o CS2 (0 escritas, retorno 2560 preservado).
    for _ in 0..25 {
        clock.advance_ms(1_000);
        coord.poll(&catalog, &procs, &mut display, &clock);
    }
    assert!(coord.prepared_desktop().is_some());
    assert_eq!(display.write_count(), 1);

    // CS2 inicia encontrando o desktop já em 1920x1440: sessão assume sem reescrever vídeo!
    procs.launch(CS2_EXE, 16001, 30_000);
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert!(coord.prepared_desktop().is_none());
    let active = coord.active_session().expect("sessão ativa");
    assert_eq!(active.previous_mode, Some(DESKTOP_2560));
    assert_eq!(active.applied_mode, Some(GAME_1920));
    assert_eq!(active.return_target, Some(DESKTOP_2560));
    assert_eq!(display.write_count(), 1);

    // Ao fechar o CS2, o desktop volta para 2560x1440 (e não para o 1920 preparado!).
    procs.close_all();
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert!(coord.active_session().is_none());
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
    assert_eq!(display.write_count(), 2);
    assert!(coord.journal().snapshot().is_none());
}

/// Se o usuário preparar o desktop mas desistir de abrir o jogo, o prazo expira e restaura 2560x1440.
#[test]
fn preparar_desktop_expira_e_restaura_se_jogo_nao_abrir() {
    let catalog = cs2_catalog(GAME_1920, ReturnPolicy::Automatic);
    let profile = catalog.get("cs2").unwrap().clone();
    let mut display = default_display();
    let procs = SimProcesses::default();
    let mut clock = SimClock::new(1_000);
    let mut coord = SessionCoordinator::new(SimJournal::default());

    coord
        .prepare_desktop(&profile, 30_000, &mut display, &clock)
        .unwrap();
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));

    clock.advance_ms(29_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert!(coord.prepared_desktop().is_some());
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));

    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert!(coord.prepared_desktop().is_none());
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
    assert!(coord.journal().snapshot().is_none());
}

/// Cancelar o preparo manualmente ou pausar o monitoramento devolve o desktop imediatamente.
#[test]
fn preparar_desktop_cancelamento_e_pausa_restauram_imediatamente() {
    let catalog = cs2_catalog(GAME_1920, ReturnPolicy::Automatic);
    let profile = catalog.get("cs2").unwrap().clone();
    let mut display = default_display();
    let clock = SimClock::new(1_000);
    let mut coord = SessionCoordinator::new(SimJournal::default());

    coord
        .prepare_desktop(&profile, 60_000, &mut display, &clock)
        .unwrap();
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));
    assert!(coord.cancel_prepared_desktop(&mut display));
    assert!(coord.prepared_desktop().is_none());
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
    assert!(coord.journal().snapshot().is_none());

    // Mesmo comportamento ao pausar o monitoramento durante o preparo.
    coord
        .prepare_desktop(&profile, 60_000, &mut display, &clock)
        .unwrap();
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));
    coord.pause_and_release(&mut display);
    assert!(coord.prepared_desktop().is_none());
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
    assert!(coord.journal().snapshot().is_none());
}

/// Queda durante o preparo pré-abertura:
/// 1) Sem jogo aberto ao religar -> restaura 2560x1440 a partir do diário.
/// 2) Com CS2 aberto durante a queda -> adota a sessão viva mantendo retorno 2560x1440 sem escrita extra.
#[test]
fn preparar_desktop_queda_com_ou_sem_jogo_recupera_corretamente() {
    let catalog = cs2_catalog(GAME_1920, ReturnPolicy::Automatic);
    let profile = catalog.get("cs2").unwrap().clone();
    let mut display = default_display();
    let mut procs = SimProcesses::default();
    let clock = SimClock::new(1_000);

    // Caso 1: queda durante o preparo e nenhum jogo foi aberto.
    let journal = SimJournal::default();
    let mut coord1 = SessionCoordinator::new(journal);
    coord1
        .prepare_desktop(&profile, 60_000, &mut display, &clock)
        .unwrap();
    let saved_journal = coord1.journal().clone();
    drop(coord1);

    let mut recovered1 = SessionCoordinator::new(saved_journal);
    recovered1.reconcile_startup(&catalog, &procs, &mut display);
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
    assert!(recovered1.journal().snapshot().is_none());

    // Caso 2: queda durante o preparo, CS2 abriu nesse meio-tempo e continua rodando em 1920x1440.
    let mut coord2 = SessionCoordinator::new(SimJournal::default());
    coord2
        .prepare_desktop(&profile, 60_000, &mut display, &clock)
        .unwrap();
    let writes_before = display.write_count();
    let saved_journal2 = coord2.journal().clone();
    drop(coord2);

    procs.launch(CS2_EXE, 17001, 45_000);
    let mut recovered2 = SessionCoordinator::new(saved_journal2);
    recovered2.reconcile_startup(&catalog, &procs, &mut display);
    assert_eq!(display.write_count(), writes_before);
    let active = recovered2.active_session().expect("sessão retomada");
    assert_eq!(active.return_target, Some(DESKTOP_2560));
}

/// Opção A (Alt+Tab instantâneo em tela cheia SDL3): sincroniza o modo persistente durante a partida
/// gravando `persistent_return_target` no diário antes da troca e restaurando ativo + Registro ao fechar.
#[test]
fn sincronizar_modo_persistente_mantem_registro_no_jogo_e_restaura_ativo_e_registro_ao_sair() {
    let mut catalog = ProfileCatalog::new();
    let profile = GameProfile::new(
        "cs2-persist",
        "Counter-Strike 2",
        CS2_EXE,
        VideoSettings {
            enabled: true,
            monitor: monitor(),
            target_mode: GAME_1920,
            scaling: ScalingMode::Stretched,
            persist_during_session: true,
            return_policy: ReturnPolicy::Automatic,
        },
    )
    .unwrap();
    catalog.add(profile).unwrap();

    let mut display = default_display();
    let mut procs = SimProcesses::default();
    let mut clock = SimClock::new(1_000);
    let mut coord = SessionCoordinator::new(SimJournal::default());

    assert_eq!(display.persistent_mode(&monitor()), Some(DESKTOP_2560));

    procs.launch(CS2_EXE, 18001, 50_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));
    assert_eq!(display.persistent_mode(&monitor()), Some(GAME_1920));
    assert_eq!(
        coord.journal().snapshot().unwrap().persistent_return_target,
        Some(DESKTOP_2560)
    );

    // Ao fechar o jogo, tanto o modo ativo quanto o Registro voltam para 2560x1440.
    procs.close_all();
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
    assert_eq!(display.persistent_mode(&monitor()), Some(DESKTOP_2560));
    assert!(coord.journal().snapshot().is_none());
}

/// Queda com modo persistente sincronizado: mesmo que o modo ativo já esteja em 2560x1440,
/// a recuperação ainda corrige o Registro preso em 1920x1440 antes de limpar o diário.
#[test]
fn queda_com_modo_persistente_restaura_registro_mesmo_se_ativo_ja_voltou() {
    let catalog = cs2_catalog(GAME_1920, ReturnPolicy::Automatic);
    let mut display = default_display();
    coreshift_core::sessions::DisplayAdapter::apply_mode_persistent(
        &mut display,
        &monitor(),
        GAME_1920,
        ScalingMode::Stretched,
    )
    .unwrap();
    display.set_external_mode(&monitor(), DESKTOP_2560); // ativo voltou a 2K, mas Registro ficou em 1920!
    display.clear_writes();

    let saved = DisplayRecoveryRecord {
        revision: 2,
        profile_id: "cs2".into(),
        instances: vec![InstanceId::new(CS2_EXE, 19001, 60_000)],
        monitor: monitor(),
        previous_mode: DESKTOP_2560,
        requested_mode: GAME_1920,
        return_target: DESKTOP_2560,
        persistent_return_target: Some(DESKTOP_2560),
        phase: RecoveryPhase::ActiveSession,
        observed_conflict_mode: None,
    };
    let procs = SimProcesses::default();
    let mut coord = SessionCoordinator::new(SimJournal::with_record(saved));
    coord.reconcile_startup(&catalog, &procs, &mut display);

    assert_eq!(display.write_count(), 1);
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
    assert_eq!(display.persistent_mode(&monitor()), Some(DESKTOP_2560));
    assert!(coord.journal().snapshot().is_none());
}

/// Conflito pós-queda com modo persistente sincronizado: escolher "Restaurar salvo"
/// devolve TANTO o modo ativo QUANTO o modo persistente no Registro para 2560x1440.
#[test]
fn conflito_com_modo_persistente_restaura_ativo_e_registro_ao_escolher_restaurar_salvo() {
    let catalog = cs2_catalog(GAME_1920, ReturnPolicy::Automatic);
    let mut display = default_display();
    coreshift_core::sessions::DisplayAdapter::apply_mode_persistent(
        &mut display,
        &monitor(),
        GAME_1920,
        ScalingMode::Stretched,
    )
    .unwrap();
    // Terceiro modo (1920x1080) encontrado na tela, enquanto o Registro ainda está em 1920x1440.
    display.set_external_mode(&monitor(), THIRD_1920_1080);
    display.clear_writes();

    let saved = DisplayRecoveryRecord {
        revision: 2,
        profile_id: "cs2".into(),
        instances: vec![InstanceId::new(CS2_EXE, 20001, 70_000)],
        monitor: monitor(),
        previous_mode: DESKTOP_2560,
        requested_mode: GAME_1920,
        return_target: DESKTOP_2560,
        persistent_return_target: Some(DESKTOP_2560),
        phase: RecoveryPhase::ActiveSession,
        observed_conflict_mode: None,
    };
    let procs = SimProcesses::default();
    let mut coord = SessionCoordinator::new(SimJournal::with_record(saved));
    coord.reconcile_startup(&catalog, &procs, &mut display);
    assert!(coord.pending_conflict().is_some());
    assert_eq!(display.write_count(), 0);

    coord
        .resolve_conflict(ConflictResolution::RestoreSavedTarget, &mut display)
        .unwrap();
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
    assert_eq!(display.persistent_mode(&monitor()), Some(DESKTOP_2560));
    assert!(coord.journal().snapshot().is_none());
    assert!(coord.pending_conflict().is_none());
}

/// Divergência externa durante partida com modo persistente ligado: a reaplicação após 800 ms
/// restaura também o Registro para 1920x1440, e o encerramento devolve ambos para 2560x1440.
#[test]
fn divergencia_externa_com_modo_persistente_reaplica_tambem_no_registro() {
    let mut catalog = ProfileCatalog::new();
    let profile = GameProfile::new(
        "cs2-persist",
        "Counter-Strike 2",
        CS2_EXE,
        VideoSettings {
            enabled: true,
            monitor: monitor(),
            target_mode: GAME_1920,
            scaling: ScalingMode::Stretched,
            persist_during_session: true,
            return_policy: ReturnPolicy::Automatic,
        },
    )
    .unwrap();
    catalog.add(profile).unwrap();

    let mut display = default_display();
    let mut procs = SimProcesses::default();
    let mut clock = SimClock::new(1_000);
    let mut coord = SessionCoordinator::new(SimJournal::default());

    procs.launch(CS2_EXE, 21001, 80_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));
    assert_eq!(display.persistent_mode(&monitor()), Some(GAME_1920));

    // Divergência externa altera ativo e persistente para 2560x1440 durante a partida.
    coreshift_core::sessions::DisplayAdapter::apply_mode_persistent(
        &mut display,
        &monitor(),
        DESKTOP_2560,
        ScalingMode::DriverDefault,
    )
    .unwrap();

    clock.advance_ms(500);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));

    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));
    assert_eq!(display.persistent_mode(&monitor()), Some(GAME_1920));

    // Ao fechar o jogo, devolve ativo e Registro para 2560x1440.
    procs.close_all();
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
    assert_eq!(display.persistent_mode(&monitor()), Some(DESKTOP_2560));
    assert!(coord.journal().snapshot().is_none());
}

/// Achado #2: abrir um jogo durante o teste de 10 s não deixa a resolução temporária do teste como desktop.
#[test]
fn abrir_jogo_durante_teste_10s_preserva_desktop_original() {
    let mut catalog = ProfileCatalog::new();
    catalog
        .add(
            GameProfile::new(
                "cs2",
                "Counter-Strike 2",
                CS2_EXE,
                VideoSettings {
                    enabled: true,
                    monitor: monitor(),
                    target_mode: GAME_1920,
                    scaling: ScalingMode::DriverDefault,
                    persist_during_session: false,
                    return_policy: ReturnPolicy::Automatic,
                },
            )
            .unwrap(),
        )
        .unwrap();

    let mut display = default_display();
    let mut procs = SimProcesses::default();
    let mut clock = SimClock::new(1_000);
    let mut coord = SessionCoordinator::new(SimJournal::default());

    // Ciclo ocioso inicial registra 2560x1440.
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(coord.idle_mode(&monitor()), Some(DESKTOP_2560));

    // Simula teste manual de 10 s aplicando THIRD_1920_1080 no monitor.
    display.set_external_mode(&monitor(), THIRD_1920_1080);
    coord.set_manual_test_origin(Some((monitor(), DESKTOP_2560)));

    // Durante o teste (sem jogo), idle_snapshots NÃO é contaminado pela resolução temporária.
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(coord.idle_mode(&monitor()), Some(DESKTOP_2560));

    // Jogo abre durante o teste: herda DESKTOP_2560 como retorno, não THIRD_1920_1080!
    procs.launch(CS2_EXE, 22001, 90_000);
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));
    assert_eq!(
        coord.active_session().and_then(|s| s.return_target),
        Some(DESKTOP_2560)
    );

    // Ao fechar o jogo, devolve DESKTOP_2560 (nunca a resolução do teste!).
    procs.close_all();
    clock.advance_ms(1_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
}

/// Achado #3: após 4 falhas consecutivas de restauração, escala para conflito resolvível em vez de travar.
#[test]
fn quatro_falhas_de_restauracao_escalam_para_conflito_resolvivel() {
    let mut catalog = ProfileCatalog::new();
    catalog
        .add(
            GameProfile::new(
                "cs2",
                "Counter-Strike 2",
                CS2_EXE,
                VideoSettings {
                    enabled: true,
                    monitor: monitor(),
                    target_mode: GAME_1920,
                    scaling: ScalingMode::DriverDefault,
                    persist_during_session: false,
                    return_policy: ReturnPolicy::Automatic,
                },
            )
            .unwrap(),
        )
        .unwrap();

    let mut display = default_display();
    let mut procs = SimProcesses::default();
    let mut clock = SimClock::new(1_000);
    let mut coord = SessionCoordinator::new(SimJournal::default());

    procs.launch(CS2_EXE, 23001, 95_000);
    coord.poll(&catalog, &procs, &mut display, &clock);
    assert_eq!(display.active_mode(&monitor()), Some(GAME_1920));

    // Simula falhas contínuas na restauração ao fechar o jogo.
    procs.close_all();
    for _ in 0..5 {
        display.fail_next_apply = Some(DisplayError::ApplyFailed("driver ocupado".into()));
        clock.advance_ms(1_000);
        coord.poll(&catalog, &procs, &mut display, &clock);
    }
    assert!(
        coord.pending_conflict().is_some(),
        "deve escalar para conflito após esgotar as 4 tentativas"
    );

    // Usuário resolve o conflito escolhendo restaurar o alvo salvo (agora sem falha).
    display.fail_next_apply = None;
    coord
        .resolve_conflict(ConflictResolution::RestoreSavedTarget, &mut display)
        .unwrap();
    assert!(coord.pending_conflict().is_none());
    assert_eq!(display.active_mode(&monitor()), Some(DESKTOP_2560));
}
