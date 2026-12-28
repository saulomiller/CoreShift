//! Gestão de recursos complementares da sessão: energia, tecla Windows e prioridades CPU/GPU.
use crate::recovery::InstanceId;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PriorityLevel {
    Idle,
    BelowNormal,
    Normal,
    AboveNormal,
    High,
    /// Observável no Windows, mas nunca oferecida nem aplicada pelo CoreShift.
    Realtime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PriorityKind {
    Cpu,
    Gpu,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PriorityState {
    Waiting { attempts: u8 },
    AlreadyMatched(PriorityLevel),
    PreservedRealtime,
    Confirmed { applied: PriorityLevel, original: PriorityLevel },
    ExternalDivergence { applied: PriorityLevel, observed: PriorityLevel },
    Unavailable(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceError {
    Failed(String),
    NotReady,
}

/// Plano de energia instalado no Windows, descoberto dinamicamente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PowerPlanInfo {
    /// GUID canônico em minúsculas (36 caracteres).
    pub guid: String,
    /// Nome amigável real do Windows ou rótulo de fallback legível.
    pub name: String,
}

pub trait PowerPlanAdapter {
    fn read_active_plan(&self) -> Result<String, ResourceError>;
    fn apply_plan(&mut self, guid: &str) -> Result<(), ResourceError>;
}

pub trait WindowsKeyBlocker {
    fn is_blocked(&self) -> bool;
    fn set_blocked(&mut self, blocked: bool) -> Result<(), ResourceError>;
}

pub trait PriorityAdapter {
    fn read_priority(
        &self,
        instance: &InstanceId,
        kind: PriorityKind,
    ) -> Result<PriorityLevel, ResourceError>;
    fn set_priority(
        &mut self,
        instance: &InstanceId,
        kind: PriorityKind,
        level: PriorityLevel,
    ) -> Result<(), ResourceError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourcePolicy {
    pub profile_id: String,
    pub power_plan_guid: Option<String>,
    pub block_windows_key: bool,
    pub cpu_priority: Option<PriorityLevel>,
    pub gpu_priority: Option<PriorityLevel>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceEvent {
    PowerPlanApplied { guid: String, original: String },
    PowerPlanRestored { guid: String },
    /// O plano pedido não existe ou foi recusado neste computador; a sessão segue sem trocar o plano.
    PowerPlanUnavailable { guid: String, reason: String },
    WindowsKeyBlocked,
    WindowsKeyReleased,
    WindowsKeyReleasePending(String),
    PriorityConfirmed { instance: InstanceId, kind: PriorityKind, level: PriorityLevel },
    PriorityExternalDivergence {
        instance: InstanceId,
        kind: PriorityKind,
        applied: PriorityLevel,
        observed: PriorityLevel,
    },
    PriorityPreservedRealtime { instance: InstanceId, kind: PriorityKind },
}

const MAX_GPU_READY_PROBES: u8 = 60;
const MAX_CPU_PROBES: u8 = 6;

/// Coordena energia, tecla Windows e prioridades CPU/GPU entre múltiplos perfis sobrepostos.
#[derive(Debug, Default)]
pub struct SessionResourcesCoordinator {
    /// Pilha de perfis ativos na ordem de entrada (o último com plano de energia controla o plano global).
    active_stack: Vec<ResourcePolicy>,
    original_power_plan: Option<String>,
    current_applied_plan: Option<String>,
    pending_key_release: bool,
    priorities: HashMap<(InstanceId, PriorityKind), PriorityState>,
    events: Vec<ResourceEvent>,
}

impl SessionResourcesCoordinator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn drain_events(&mut self) -> Vec<ResourceEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn is_key_release_pending(&self) -> bool {
        self.pending_key_release
    }

    pub fn priority_state(&self, instance: &InstanceId, kind: PriorityKind) -> Option<&PriorityState> {
        self.priorities.get(&(instance.clone(), kind))
    }

    pub fn enter_profile(
        &mut self,
        policy: ResourcePolicy,
        power: &mut dyn PowerPlanAdapter,
        keys: &mut dyn WindowsKeyBlocker,
    ) {
        self.active_stack.retain(|p| p.profile_id != policy.profile_id);
        self.active_stack.push(policy);
        self.reconcile_shared_resources(power, keys);
    }

    pub fn leave_profile(
        &mut self,
        profile_id: &str,
        power: &mut dyn PowerPlanAdapter,
        keys: &mut dyn WindowsKeyBlocker,
    ) {
        self.active_stack.retain(|p| p.profile_id != profile_id);
        self.reconcile_shared_resources(power, keys);
    }

    /// Tenta liberar novamente o bloqueio de tecla Windows caso uma liberação anterior tenha falhado.
    pub fn retry_key_release(&mut self, keys: &mut dyn WindowsKeyBlocker) -> bool {
        if !self.pending_key_release {
            return true;
        }
        if self.active_stack.iter().any(|p| p.block_windows_key) {
            return false;
        }
        match keys.set_blocked(false) {
            Ok(()) => {
                self.pending_key_release = false;
                self.events.push(ResourceEvent::WindowsKeyReleased);
                true
            }
            Err(ResourceError::Failed(msg)) => {
                self.events.push(ResourceEvent::WindowsKeyReleasePending(msg));
                false
            }
            Err(ResourceError::NotReady) => false,
        }
    }

    /// Confere e aplica/observa prioridades de CPU e GPU independentemente por instância.
    /// Após confirmada, uma alteração externa gera apenas aviso (nunca reaplica).
    pub fn sync_priorities(
        &mut self,
        profile_id: &str,
        live_instances: &[InstanceId],
        adapter: &mut dyn PriorityAdapter,
    ) {
        let Some(policy) = self
            .active_stack
            .iter()
            .find(|p| p.profile_id == profile_id)
            .cloned()
        else {
            return;
        };

        for instance in live_instances {
            for (kind, target_opt) in [
                (PriorityKind::Cpu, policy.cpu_priority),
                (PriorityKind::Gpu, policy.gpu_priority),
            ] {
                let Some(target) = target_opt else { continue };
                if target == PriorityLevel::Realtime {
                    continue;
                }
                self.sync_single_priority(instance, kind, target, adapter);
            }
        }
    }

    /// Ao encerrar ou pausar, restaura somente instâncias vivas cuja classe ainda coincida com a aplicada.
    pub fn restore_priorities_for_live(
        &mut self,
        live_instances: &HashSet<InstanceId>,
        adapter: &mut dyn PriorityAdapter,
    ) {
        let keys_to_check: Vec<(InstanceId, PriorityKind)> =
            self.priorities.keys().cloned().collect();
        for key in keys_to_check {
            if let Some(PriorityState::Confirmed { applied, original }) =
                self.priorities.get(&key).cloned()
                && live_instances.contains(&key.0)
                && adapter.read_priority(&key.0, key.1).ok() == Some(applied)
            {
                let _ = adapter.set_priority(&key.0, key.1, original);
            }
            self.priorities.remove(&key);
        }
    }

    fn sync_single_priority(
        &mut self,
        instance: &InstanceId,
        kind: PriorityKind,
        target: PriorityLevel,
        adapter: &mut dyn PriorityAdapter,
    ) {
        let key = (instance.clone(), kind);
        match self.priorities.get(&key).cloned() {
            Some(PriorityState::AlreadyMatched(_))
            | Some(PriorityState::PreservedRealtime)
            | Some(PriorityState::ExternalDivergence { .. })
            | Some(PriorityState::Unavailable(_)) => return,
            Some(PriorityState::Confirmed { applied, .. }) => {
                // Após confirmada, divergência externa gera APENAS aviso — nenhuma reaplicação.
                if let Ok(observed) = adapter.read_priority(instance, kind)
                    && observed != applied
                {
                    self.priorities.insert(
                        key,
                        PriorityState::ExternalDivergence { applied, observed },
                    );
                    self.events.push(ResourceEvent::PriorityExternalDivergence {
                        instance: instance.clone(),
                        kind,
                        applied,
                        observed,
                    });
                }
                return;
            }
            Some(PriorityState::Waiting { attempts }) => {
                let max = match kind {
                    PriorityKind::Gpu => MAX_GPU_READY_PROBES,
                    PriorityKind::Cpu => MAX_CPU_PROBES,
                };
                if attempts >= max {
                    self.priorities.insert(
                        key,
                        PriorityState::Unavailable("limite de sondagens excedido".into()),
                    );
                    return;
                }
            }
            None => {}
        }

        let current_attempts = match self.priorities.get(&key) {
            Some(PriorityState::Waiting { attempts }) => *attempts,
            _ => 0,
        };

        let original = match adapter.read_priority(instance, kind) {
            Ok(level) => level,
            Err(ResourceError::NotReady) => {
                self.priorities.insert(
                    key,
                    PriorityState::Waiting {
                        attempts: current_attempts + 1,
                    },
                );
                return;
            }
            Err(ResourceError::Failed(msg)) => {
                self.priorities.insert(key, PriorityState::Unavailable(msg));
                return;
            }
        };

        if original == PriorityLevel::Realtime {
            self.priorities
                .insert(key, PriorityState::PreservedRealtime);
            self.events.push(ResourceEvent::PriorityPreservedRealtime {
                instance: instance.clone(),
                kind,
            });
            return;
        }

        if original == target {
            self.priorities
                .insert(key, PriorityState::AlreadyMatched(original));
            return;
        }

        match adapter.set_priority(instance, kind, target) {
            Ok(()) => {
                if adapter.read_priority(instance, kind).ok() == Some(target) {
                    self.priorities.insert(
                        key,
                        PriorityState::Confirmed {
                            applied: target,
                            original,
                        },
                    );
                    self.events.push(ResourceEvent::PriorityConfirmed {
                        instance: instance.clone(),
                        kind,
                        level: target,
                    });
                } else {
                    self.priorities.insert(
                        key,
                        PriorityState::Unavailable("prioridade não confirmada após escrita".into()),
                    );
                }
            }
            Err(ResourceError::NotReady) => {
                self.priorities.insert(
                    key,
                    PriorityState::Waiting {
                        attempts: current_attempts + 1,
                    },
                );
            }
            Err(ResourceError::Failed(msg)) => {
                self.priorities.insert(key, PriorityState::Unavailable(msg));
            }
        }
    }

    fn reconcile_shared_resources(
        &mut self,
        power: &mut dyn PowerPlanAdapter,
        keys: &mut dyn WindowsKeyBlocker,
    ) {
        // 1. Tecla Windows: bloqueada enquanto pelo menos 1 perfil ativo pedir bloqueio.
        let want_block = self.active_stack.iter().any(|p| p.block_windows_key);
        if want_block && !keys.is_blocked() {
            if keys.set_blocked(true).is_ok() {
                self.pending_key_release = false;
                self.events.push(ResourceEvent::WindowsKeyBlocked);
            }
        } else if !want_block && keys.is_blocked() {
            match keys.set_blocked(false) {
                Ok(()) => {
                    self.pending_key_release = false;
                    self.events.push(ResourceEvent::WindowsKeyReleased);
                }
                Err(ResourceError::Failed(msg)) => {
                    self.pending_key_release = true;
                    self.events.push(ResourceEvent::WindowsKeyReleasePending(msg));
                }
                Err(ResourceError::NotReady) => {
                    self.pending_key_release = true;
                }
            }
        }

        // 2. Plano de energia: último perfil ativo com plano definido controla o plano global.
        let desired_plan = self
            .active_stack
            .iter()
            .rev()
            .find_map(|p| p.power_plan_guid.clone());

        match desired_plan {
            Some(target) => {
                if self.current_applied_plan.as_deref() != Some(target.as_str()) {
                    let orig_candidate = if self.original_power_plan.is_none() {
                        match power.read_active_plan() {
                            Ok(orig) if !orig.is_empty() => Some(orig),
                            Ok(_) => {
                                self.events.push(ResourceEvent::PowerPlanUnavailable {
                                    guid: target,
                                    reason: "plano original desconhecido".into(),
                                });
                                return;
                            }
                            Err(err) => {
                                let reason = match err {
                                    ResourceError::Failed(msg) => msg,
                                    ResourceError::NotReady => "powrprof não está pronto".into(),
                                };
                                self.events.push(ResourceEvent::PowerPlanUnavailable {
                                    guid: target,
                                    reason,
                                });
                                return;
                            }
                        }
                    } else {
                        None
                    };
                    let result = power.apply_plan(&target);
                    let confirmed = result.is_ok()
                        && power.read_active_plan().ok().as_deref() == Some(target.as_str());
                    if confirmed {
                        if self.original_power_plan.is_none() {
                            self.original_power_plan = orig_candidate;
                        }
                        let orig = self.original_power_plan.clone().unwrap_or_default();
                        self.current_applied_plan = Some(target.clone());
                        self.events.push(ResourceEvent::PowerPlanApplied {
                            guid: target,
                            original: orig,
                        });
                    } else {
                        let reason = match result {
                            Err(ResourceError::Failed(msg)) => msg,
                            Err(ResourceError::NotReady) => "powrprof não está pronto".into(),
                            Ok(()) => "plano não confirmado após escrita".into(),
                        };
                        self.events.push(ResourceEvent::PowerPlanUnavailable {
                            guid: target,
                            reason,
                        });
                    }
                }
            }
            None => {
                if self.current_applied_plan.take().is_some() {
                    if let Some(orig) = self.original_power_plan.take()
                        && !orig.is_empty()
                        && power.read_active_plan().ok().as_deref() != Some(orig.as_str())
                        && power.apply_plan(&orig).is_ok()
                        && power.read_active_plan().ok().as_deref() == Some(orig.as_str())
                    {
                        self.events
                            .push(ResourceEvent::PowerPlanRestored { guid: orig });
                    }
                } else {
                    // Nenhum plano foi aplicado pela sessão: nada a restaurar, nenhuma escrita.
                    self.original_power_plan = None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MissingPlanPower {
        active: String,
        writes: Vec<String>,
    }
    impl PowerPlanAdapter for MissingPlanPower {
        fn read_active_plan(&self) -> Result<String, ResourceError> {
            Ok(self.active.clone())
        }
        fn apply_plan(&mut self, guid: &str) -> Result<(), ResourceError> {
            self.writes.push(guid.to_string());
            Err(ResourceError::Failed(format!("plano {guid} inexistente")))
        }
    }

    #[derive(Default)]
    struct Keys {
        blocked: bool,
    }
    impl WindowsKeyBlocker for Keys {
        fn is_blocked(&self) -> bool {
            self.blocked
        }
        fn set_blocked(&mut self, blocked: bool) -> Result<(), ResourceError> {
            self.blocked = blocked;
            Ok(())
        }
    }

    #[test]
    fn missing_power_plan_emits_unavailable_and_does_not_restore_spurious_plan() {
        let mut power = MissingPlanPower {
            active: "balanced".into(),
            writes: Vec::new(),
        };
        let mut keys = Keys::default();
        let mut res = SessionResourcesCoordinator::new();
        res.enter_profile(
            ResourcePolicy {
                profile_id: "p-0".into(),
                power_plan_guid: Some("8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c".into()),
                block_windows_key: true,
                cpu_priority: Some(PriorityLevel::High),
                gpu_priority: None,
            },
            &mut power,
            &mut keys,
        );
        let events = res.drain_events();
        assert!(keys.blocked, "tecla Windows continua funcionando sem o plano");
        assert!(events.contains(&ResourceEvent::WindowsKeyBlocked));
        assert!(events.iter().any(|e| matches!(
            e,
            ResourceEvent::PowerPlanUnavailable { guid, .. }
                if guid == "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c"
        )));
        assert!(!events.iter().any(|e| matches!(e, ResourceEvent::PowerPlanApplied { .. })));

        res.leave_profile("p-0", &mut power, &mut keys);
        let events = res.drain_events();
        assert!(!keys.blocked);
        assert!(!events.iter().any(|e| matches!(e, ResourceEvent::PowerPlanRestored { .. })));
        // Uma única tentativa (a do plano ausente); nenhuma escrita espúria do plano original.
        assert_eq!(power.writes, vec!["8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c".to_string()]);
        assert_eq!(power.active, "balanced");
    }

    struct UnreadablePower {
        writes: Vec<String>,
    }
    impl PowerPlanAdapter for UnreadablePower {
        fn read_active_plan(&self) -> Result<String, ResourceError> {
            Err(ResourceError::Failed("powrprof indisponível".into()))
        }
        fn apply_plan(&mut self, guid: &str) -> Result<(), ResourceError> {
            self.writes.push(guid.to_string());
            Ok(())
        }
    }

    #[test]
    fn unreadable_original_power_plan_blocks_write() {
        let mut power = UnreadablePower { writes: Vec::new() };
        let mut keys = Keys::default();
        let mut res = SessionResourcesCoordinator::new();
        res.enter_profile(
            ResourcePolicy {
                profile_id: "p-0".into(),
                power_plan_guid: Some("8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c".into()),
                block_windows_key: true,
                cpu_priority: None,
                gpu_priority: None,
            },
            &mut power,
            &mut keys,
        );
        assert!(power.writes.is_empty(), "nunca alterar energia sem conhecer o plano original");
        assert!(keys.blocked);
        let events = res.drain_events();
        assert!(events.iter().any(|e| matches!(e, ResourceEvent::PowerPlanUnavailable { .. })));
    }
}
