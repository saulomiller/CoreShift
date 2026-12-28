//! Testes da Fase 6: catálogo dos 27 ajustes de Sistema (`sistema.md`), strings compostas e falha parcial.
use coreshift_core::tweaks::{
    CATALOG, ObservedState, RegValue, SystemStore, TargetKind, TweakError, TweaksCoordinator,
    find_spec,
};
use std::collections::HashMap;

#[derive(Default)]
struct FakeStore {
    values: HashMap<String, RegValue>,
    fail_on_write_index: Option<usize>,
    write_count: usize,
}

impl FakeStore {
    fn key(target: &TargetKind) -> String {
        match target {
            TargetKind::RegDword { hive, path, name, .. }
            | TargetKind::RegString { hive, path, name, .. }
            | TargetKind::RegCompositeDirectX { hive, path, name }
            | TargetKind::RegCompositeSettingsHome { hive, path, name } => {
                format!("{hive:?}\\{path}\\{name}")
            }
            TargetKind::Spi { get_action, set_action } => format!("SPI:{get_action}:{set_action}"),
        }
    }
}

impl SystemStore for FakeStore {
    fn read(&self, target: &TargetKind) -> Result<Option<RegValue>, TweakError> {
        Ok(self.values.get(&Self::key(target)).cloned())
    }

    fn write(&mut self, target: &TargetKind, value: Option<&RegValue>) -> Result<(), TweakError> {
        if self.fail_on_write_index == Some(self.write_count) {
            return Err(TweakError::Io("acesso negado no segundo destino".into()));
        }
        self.write_count += 1;
        let k = Self::key(target);
        match value {
            Some(v) => {
                self.values.insert(k, v.clone());
            }
            None => {
                self.values.remove(&k);
            }
        }
        Ok(())
    }
}

#[test]
fn catalogo_tem_exatamente_27_ajustes_32_destinos_registro_e_2_spi() {
    assert_eq!(CATALOG.len(), 27);
    let mut reg_targets = 0usize;
    let mut spi_targets = 0usize;
    for spec in CATALOG {
        for t in spec.targets {
            match t {
                TargetKind::Spi { .. } => spi_targets += 1,
                _ => reg_targets += 1,
            }
        }
    }
    assert_eq!(reg_targets, 32);
    assert_eq!(spi_targets, 2);
}

#[test]
fn windowed_optimizations_distingue_desconhecido_e_preserva_campos_de_terceiros_na_restauracao() {
    let spec = find_spec("WindowedOptimizations").unwrap();
    let mut store = FakeStore::default();
    let mut coord = TweaksCoordinator::new();

    // Ausência do campo -> Unknown (não confundir com Off).
    store.values.insert(
        FakeStore::key(&spec.targets[0]),
        RegValue::Text("VRROptimizeEnable=1;".into()),
    );
    assert_eq!(
        coord.read_state(spec, 26100, &store),
        ObservedState::Unknown
    );

    // Liga WindowedOptimizations preservando VRROptimizeEnable=1.
    coord.apply(spec, true, 26100, true, &mut store).unwrap();
    assert_eq!(coord.read_state(spec, 26100, &store), ObservedState::On);

    // Terceiro adiciona outro campo posteriormente (ex.: AutoHDR=1).
    let live = match store.read(&spec.targets[0]).unwrap().unwrap() {
        RegValue::Text(s) => s,
        _ => unreachable!(),
    };
    store.values.insert(
        FakeStore::key(&spec.targets[0]),
        RegValue::Text(format!("{live}AutoHDR=1;")),
    );

    // Restaurar deve remover apenas SwapEffectUpgradeEnable e preservar VRROptimizeEnable=1 e AutoHDR=1!
    coord.restore(spec, &mut store).unwrap();
    let restored = match store.read(&spec.targets[0]).unwrap().unwrap() {
        RegValue::Text(s) => s,
        _ => unreachable!(),
    };
    assert!(restored.contains("VRROptimizeEnable=1;"));
    assert!(restored.contains("AutoHDR=1;"));
    assert!(!restored.contains("SwapEffectUpgradeEnable"));
}

#[test]
fn falha_parcial_em_ajuste_multi_destino_reporta_progresso_e_pro_plus_e_verificado() {
    let mut store = FakeStore::default();
    let mut coord = TweaksCoordinator::new();

    // Pro+ bloqueia edição em Windows Home.
    let bg_apps = find_spec("BackgroundApps").unwrap();
    assert_eq!(
        coord.apply(bg_apps, false, 26100, false, &mut store),
        Err(TweakError::RequiresProPlus)
    );

    // Falha no 2º destino de SuggestedContent (3 destinos) relata sucesso parcial (1/3).
    let suggested = find_spec("SuggestedContent").unwrap();
    store.fail_on_write_index = Some(1);
    assert!(matches!(
        coord.apply(suggested, false, 26100, true, &mut store),
        Err(TweakError::PartialWrite {
            succeeded: 1,
            total: 3,
            ..
        })
    ));
    assert!(coord.has_backup("SuggestedContent"));
}
