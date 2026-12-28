//! Identificadores persistidos e nomes de exibição são independentes.
use crate::model::{ENERGY, Field, Label, MONITORS, Profile, RETURNS};
use coreshift_core::{
    profiles::{DisplayMode, MonitorId, MonitorInfo},
    resources::PowerPlanInfo,
};
use std::{
    collections::{BTreeMap, HashSet},
    sync::{Mutex, OnceLock},
};

pub fn intern_label(value: &str) -> Label {
    static LABELS: OnceLock<Mutex<HashSet<Label>>> = OnceLock::new();
    let mut names = LABELS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(&name) = names.get(value) {
        return name;
    }
    let name: Label = Box::leak(value.to_owned().into_boxed_str());
    names.insert(name);
    name
}

pub fn resolution(m: DisplayMode) -> Label {
    intern_label(&format!("{} × {}", m.width, m.height))
}
pub fn rate(m: DisplayMode) -> Label {
    intern_label(&format!("{} Hz", m.hz))
}
pub fn mode_text(m: DisplayMode) -> String {
    format!("{} × {} · {} Hz", m.width, m.height, m.hz)
}

#[derive(Default)]
pub struct Hardware {
    pub monitors: Vec<MonitorInfo>,
    screens: Vec<(Label, Label)>,
    power: Vec<(Label, Label)>,
    modes: Vec<Vec<(Label, Vec<Label>)>>,
    returns: Vec<Vec<Label>>,
}

impl Hardware {
    pub fn new(monitors: Vec<MonitorInfo>, plans: Vec<PowerPlanInfo>) -> Self {
        let mut hw = Self::default();
        for (i, mon) in monitors.iter().enumerate() {
            let id = intern_label(mon.id.as_str());
            let prefix = if mon.is_primary {
                "Principal".to_owned()
            } else {
                format!("Monitor {}", i + 1)
            };
            let name = if mon.friendly_name.is_empty() {
                prefix
            } else {
                format!("{prefix} · {}", mon.friendly_name)
            };
            hw.screens.push((id, intern_label(&name)));
            let mut modes = BTreeMap::new();
            let mut back = vec![RETURNS[0]];
            for m in &mon.supported_modes {
                if m.validate().is_ok() {
                    modes
                        .entry((m.width, m.height))
                        .or_insert_with(Vec::new)
                        .push(*m);
                }
            }
            let mut sizes = Vec::new();
            for (_, mut group) in modes.into_iter().rev() {
                group.sort_unstable_by_key(|m| std::cmp::Reverse(m.hz));
                group.dedup();
                let mut rates = Vec::new();
                for &m in &group {
                    rates.push(rate(m));
                    back.push(intern_label(&mode_text(m)));
                }
                sizes.push((resolution(group[0]), rates));
            }
            hw.modes.push(sizes);
            hw.returns.push(back);
        }
        hw.monitors = monitors;
        hw.power.push((ENERGY[0], ENERGY[0]));
        for plan in plans {
            let mut title = plan.name.clone();
            let mut count = 1;
            while hw.power.iter().any(|(_, name)| *name == title) {
                count += 1;
                title = format!("{} ({count})", plan.name);
            }
            hw.power
                .push((intern_label(&plan.guid), intern_label(&title)));
        }
        hw
    }

    #[cfg(windows)]
    pub fn discover() -> Self {
        use coreshift_windows::{
            display::{WinDisplayAdapter, invalidate_mode_cache},
            power::WinPowerPlanAdapter,
        };
        invalidate_mode_cache();
        let plans = WinPowerPlanAdapter.installed_plans().unwrap_or_else(|e| {
            coreshift_core::logging::warn(
                "power",
                format!("não foi possível enumerar planos: {e:?}"),
            );
            Vec::new()
        });
        Self::new(WinDisplayAdapter.enumerate_monitors(), plans)
    }

    fn index(&self, screen: Label) -> Option<usize> {
        if screen == MONITORS[0] || screen == "PRIMARY" {
            self.monitors.iter().position(|m| m.is_primary)
        } else if screen == MONITORS[1] {
            self.monitors.iter().position(|m| !m.is_primary)
        } else {
            self.screens.iter().position(|(id, _)| *id == screen)
        }
    }
    pub fn monitor_id(&self, screen: Label) -> Option<MonitorId> {
        self.index(screen).map(|i| self.monitors[i].id.clone())
    }
    pub fn selected(&self, field: Field, value: Label) -> Label {
        match field {
            Field::Monitor => self
                .index(value)
                .map(|i| self.screens[i].1)
                .unwrap_or("Monitor desconectado"),
            Field::Energy => self
                .power
                .iter()
                .find(|(id, _)| *id == value)
                .map(|(_, name)| *name)
                .unwrap_or("Plano indisponível"),
            _ => value,
        }
    }
    pub fn key(&self, field: Field, value: Label) -> Label {
        let pairs = match field {
            Field::Monitor => &self.screens,
            Field::Energy => &self.power,
            _ => return value,
        };
        pairs
            .iter()
            .find(|(_, name)| *name == value)
            .map(|(id, _)| *id)
            .unwrap_or(value)
    }
    pub fn choices(&self, p: &Profile, f: Field) -> Vec<Label> {
        if f == Field::Monitor {
            return self.screens.iter().map(|&(_, label)| label).collect();
        }
        if f == Field::Energy {
            return self.power.iter().map(|&(_, label)| label).collect();
        }
        let Some(i) = self.index(p.screen) else {
            return vec![];
        };
        match f {
            Field::Mode => self.modes[i].iter().map(|(res, _)| *res).collect(),
            Field::Rate => self.modes[i]
                .iter()
                .find(|(res, _)| *res == p.mode)
                .map(|(_, hz)| hz.clone())
                .unwrap_or_default(),
            Field::Return => self.returns[i].clone(),
            _ => vec![],
        }
    }
    // Nunca altera escolhas anteriores só por carregar o perfil ou reconectar um monitor.
    pub fn adjust(&self, p: &mut Profile, fresh: bool) {
        let Some(i) = self.index(p.screen) else {
            return;
        };
        let active = self.monitors[i].active_mode;
        if fresh || !self.modes[i].iter().any(|(res, _)| *res == p.mode) {
            p.mode = resolution(active);
            p.rate = rate(active);
        }
        let rates = self.choices(p, Field::Rate);
        if !rates.contains(&p.rate)
            && let Some(&hz) = rates.first()
        {
            p.rate = hz;
        }
    }

    pub fn power_target(&self, value: Label) -> Option<String> {
        self.power
            .iter()
            .skip(1)
            .find(|(id, _)| *id == value)
            .map(|(id, _)| id.to_string())
    }
}
