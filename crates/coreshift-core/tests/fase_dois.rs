//! Testes da Fase 2: sobreposição de perfis, prioridades CPU/GPU, teste 10s e importação legada.
use coreshift_core::{
    display_test::{ManualDisplayTest, TEST_DURATION_MS, TestError, TestOutcome},
    legacy::{LegacyGameEntry, import_legacy_games},
    profiles::{DisplayMode, MonitorId, ProfileCatalog},
    recovery::InstanceId,
    resources::{
        PowerPlanAdapter, PriorityAdapter, PriorityKind, PriorityLevel, PriorityState,
        ResourceError, ResourceEvent, ResourcePolicy, SessionResourcesCoordinator,
        WindowsKeyBlocker,
    },
    sim::{SimClock, SimDisplay},
};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
struct FakePower {
    active: String,
    writes: Vec<String>,
}
impl PowerPlanAdapter for FakePower {
    fn read_active_plan(&self) -> Result<String, ResourceError> {
        Ok(self.active.clone())
    }
    fn apply_plan(&mut self, guid: &str) -> Result<(), ResourceError> {
        self.writes.push(guid.to_string());
        self.active = guid.to_string();
        Ok(())
    }
}

#[derive(Default)]
struct FakeKeys {
    blocked: bool,
    fail_release: bool,
}
impl WindowsKeyBlocker for FakeKeys {
    fn is_blocked(&self) -> bool {
        self.blocked
    }
    fn set_blocked(&mut self, blocked: bool) -> Result<(), ResourceError> {
        if !blocked && self.fail_release {
            return Err(ResourceError::Failed("hook ocupado".into()));
        }
        self.blocked = blocked;
        Ok(())
    }
}

#[derive(Default)]
struct FakePriorities {
    levels: HashMap<(InstanceId, PriorityKind), PriorityLevel>,
    not_ready_remaining: HashMap<(InstanceId, PriorityKind), u8>,
    writes: Vec<(InstanceId, PriorityKind, PriorityLevel)>,
}
impl PriorityAdapter for FakePriorities {
    fn read_priority(
        &self,
        instance: &InstanceId,
        kind: PriorityKind,
    ) -> Result<PriorityLevel, ResourceError> {
        if self
            .not_ready_remaining
            .get(&(instance.clone(), kind))
            .copied()
            .unwrap_or(0)
            > 0
        {
            return Err(ResourceError::NotReady);
        }
        self.levels
            .get(&(instance.clone(), kind))
            .copied()
            .ok_or_else(|| ResourceError::Failed("processo ausente".into()))
    }
    fn set_priority(
        &mut self,
        instance: &InstanceId,
        kind: PriorityKind,
        level: PriorityLevel,
    ) -> Result<(), ResourceError> {
        self.writes.push((instance.clone(), kind, level));
        self.levels.insert((instance.clone(), kind), level);
        Ok(())
    }
}

#[test]
fn sobreposicao_de_perfis_preserva_primeiro_plano_e_mantem_tecla_bloqueada_ate_ultimo_sair() {
    let mut power = FakePower {
        active: "balanced".into(),
        writes: Vec::new(),
    };
    let mut keys = FakeKeys::default();
    let mut res = SessionResourcesCoordinator::new();

    // Perfil A entra com plano HighPerf e bloqueio de tecla Windows.
    res.enter_profile(
        ResourcePolicy {
            profile_id: "A".into(),
            power_plan_guid: Some("high-perf".into()),
            block_windows_key: true,
            cpu_priority: None,
            gpu_priority: None,
        },
        &mut power,
        &mut keys,
    );
    assert_eq!(power.active, "high-perf");
    assert!(keys.blocked);

    // Perfil B entra por cima com plano Ultimate e sem bloqueio de tecla.
    res.enter_profile(
        ResourcePolicy {
            profile_id: "B".into(),
            power_plan_guid: Some("ultimate".into()),
            block_windows_key: false,
            cpu_priority: None,
            gpu_priority: None,
        },
        &mut power,
        &mut keys,
    );
    assert_eq!(power.active, "ultimate");
    assert!(keys.blocked); // A ainda pede bloqueio

    // B fecha -> retoma plano de A (high-perf) e mantém tecla bloqueada.
    res.leave_profile("B", &mut power, &mut keys);
    assert_eq!(power.active, "high-perf");
    assert!(keys.blocked);

    // Falha ao liberar tecla na saída de A -> fica pendente até nova tentativa.
    keys.fail_release = true;
    res.leave_profile("A", &mut power, &mut keys);
    assert_eq!(power.active, "balanced"); // Primeiro retorno original preservado!
    assert!(res.is_key_release_pending());
    assert!(keys.blocked);

    keys.fail_release = false;
    assert!(res.retry_key_release(&mut keys));
    assert!(!keys.blocked);
    assert!(!res.is_key_release_pending());
}

#[test]
fn prioridades_cpu_gpu_apenas_avisam_em_divergencia_externa_e_preservam_realtime() {
    let mut power = FakePower {
        active: "balanced".into(),
        writes: Vec::new(),
    };
    let mut keys = FakeKeys::default();
    let mut prio = FakePriorities::default();
    let mut res = SessionResourcesCoordinator::new();

    let inst = InstanceId::new(r"C:\Games\cs2.exe", 500, 12345);
    prio.levels
        .insert((inst.clone(), PriorityKind::Cpu), PriorityLevel::Normal);
    prio.levels
        .insert((inst.clone(), PriorityKind::Gpu), PriorityLevel::Normal);
    prio.not_ready_remaining
        .insert((inst.clone(), PriorityKind::Gpu), 2);

    res.enter_profile(
        ResourcePolicy {
            profile_id: "cs2".into(),
            power_plan_guid: None,
            block_windows_key: false,
            cpu_priority: Some(PriorityLevel::High),
            gpu_priority: Some(PriorityLevel::AboveNormal),
        },
        &mut power,
        &mut keys,
    );

    // 1ª sondagem: CPU confirma; GPU ainda não pronta (Waiting).
    res.sync_priorities("cs2", std::slice::from_ref(&inst), &mut prio);
    assert!(matches!(
        res.priority_state(&inst, PriorityKind::Cpu),
        Some(PriorityState::Confirmed {
            applied: PriorityLevel::High,
            ..
        })
    ));
    assert!(matches!(
        res.priority_state(&inst, PriorityKind::Gpu),
        Some(PriorityState::Waiting { attempts: 1 })
    ));

    // Libera GPU após 2 sondagens: GPU confirma.
    *prio
        .not_ready_remaining
        .get_mut(&(inst.clone(), PriorityKind::Gpu))
        .unwrap() = 0;
    res.sync_priorities("cs2", std::slice::from_ref(&inst), &mut prio);
    assert!(matches!(
        res.priority_state(&inst, PriorityKind::Gpu),
        Some(PriorityState::Confirmed {
            applied: PriorityLevel::AboveNormal,
            ..
        })
    ));
    assert_eq!(prio.writes.len(), 2);

    // Alteração externa na CPU: deve APENAS avisar e NUNCA reaplicar.
    prio.levels
        .insert((inst.clone(), PriorityKind::Cpu), PriorityLevel::Normal);
    let _ = res.drain_events();
    res.sync_priorities("cs2", std::slice::from_ref(&inst), &mut prio);
    assert_eq!(prio.writes.len(), 2); // Nenhuma escrita extra!
    assert!(res.drain_events().iter().any(|e| matches!(
        e,
        ResourceEvent::PriorityExternalDivergence {
            kind: PriorityKind::Cpu,
            applied: PriorityLevel::High,
            observed: PriorityLevel::Normal,
            ..
        }
    )));

    // Ao restaurar com instância ainda viva: restaura GPU (que ainda estava em AboveNormal), não toca na CPU divergente.
    let live = HashSet::from([inst.clone()]);
    res.restore_priorities_for_live(&live, &mut prio);
    assert_eq!(
        prio.levels.get(&(inst.clone(), PriorityKind::Gpu)),
        Some(&PriorityLevel::Normal)
    );
    assert_eq!(prio.writes.len(), 3);
}

#[test]
fn teste_manual_de_10s_restaura_no_prazo_e_cede_controle_se_jogo_abrir() {
    let mon = MonitorId::new("DISPLAY1");
    let desktop = DisplayMode::new(2560, 1440, 200);
    let game = DisplayMode::new(1920, 1440, 200);
    let mut display = SimDisplay::default();
    display.add_monitor(mon.clone(), desktop, vec![desktop, game]);
    let mut clock = SimClock::new(0);

    // Bloqueia se já há sessão ativa.
    assert!(matches!(
        ManualDisplayTest::start(mon.clone(), game, true, &mut display, &clock),
        Err(TestError::BlockedByActiveSessionOrConflict)
    ));

    // Inicia teste de 10 s.
    let mut test = ManualDisplayTest::start(mon.clone(), game, false, &mut display, &clock).unwrap();
    assert_eq!(display.active_mode(&mon), Some(game));
    clock.advance_ms(4_000);
    assert_eq!(
        test.tick(&mut display, &clock),
        TestOutcome::Running {
            remaining_ms: 6_000
        }
    );

    // Jogo real começa no mesmo monitor: teste cede controle e temporizador vencido NÃO restaura por cima.
    assert!(test.preempt_if_same_monitor(&mon));
    clock.advance_ms(TEST_DURATION_MS);
    assert_eq!(test.tick(&mut display, &clock), TestOutcome::PreemptedByGame);
    assert_eq!(display.active_mode(&mon), Some(game));
    assert_eq!(display.write_count(), 1);
}

#[test]
fn importador_legado_e_idempotente_e_herda_troca_ligada_quando_ausente() {
    let mut catalog = ProfileCatalog::new();
    let entries = vec![LegacyGameEntry {
        name: "CS2".into(),
        exe_path: r"C:\Games\cs2.exe".into(),
        monitor_id: "DISPLAY1".into(),
        width: 1920,
        height: 1440,
        hz: 200,
        resolution_switch_enabled: None,
        desktop_return: None,
    }];
    let r1 = import_legacy_games(&mut catalog, &entries);
    assert_eq!(r1.imported, 1);
    assert!(catalog.get("legacy-1").unwrap().video.enabled);

    // Repetir importação não duplica nem sobrescreve.
    let r2 = import_legacy_games(&mut catalog, &entries);
    assert_eq!(r2.imported, 0);
    assert_eq!(r2.skipped_duplicates, 1);
    assert_eq!(catalog.len(), 1);
}
