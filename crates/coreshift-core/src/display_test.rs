//! Teste temporário de resolução por 10 segundos, cancelável e cedendo controle a jogos reais.
use crate::{
    profiles::{DisplayMode, MonitorId, ScalingMode},
    sessions::{Clock, DisplayAdapter, DisplayError},
};

pub const TEST_DURATION_MS: u64 = 10_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestError {
    BlockedByActiveSessionOrConflict,
    Display(DisplayError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestOutcome {
    Running { remaining_ms: u64 },
    Restored(DisplayMode),
    PreemptedByGame,
    RestoreFailed(DisplayError),
}

#[derive(Debug, Clone)]
pub struct ManualDisplayTest {
    monitor: MonitorId,
    original_mode: DisplayMode,
    target_mode: DisplayMode,
    started_at_ms: u64,
    active: bool,
}

impl ManualDisplayTest {
    pub fn start(
        monitor: MonitorId,
        target_mode: DisplayMode,
        has_active_session_or_conflict: bool,
        display: &mut dyn DisplayAdapter,
        clock: &dyn Clock,
    ) -> Result<Self, TestError> {
        Self::start_with_scaling(
            monitor,
            target_mode,
            ScalingMode::DriverDefault,
            has_active_session_or_conflict,
            display,
            clock,
        )
    }

    /// Mesmo pipeline de escala/fallback usado pela sessão de jogo; a restauração usa sempre o padrão do driver.
    pub fn start_with_scaling(
        monitor: MonitorId,
        target_mode: DisplayMode,
        scaling: ScalingMode,
        has_active_session_or_conflict: bool,
        display: &mut dyn DisplayAdapter,
        clock: &dyn Clock,
    ) -> Result<Self, TestError> {
        if has_active_session_or_conflict {
            return Err(TestError::BlockedByActiveSessionOrConflict);
        }
        let snap = display.read_display(&monitor).map_err(TestError::Display)?;
        if !snap.supported_modes.contains(&target_mode) {
            return Err(TestError::Display(DisplayError::UnsupportedMode(target_mode)));
        }
        if snap.active_mode != target_mode {
            display
                .apply_mode_with_scaling(&monitor, target_mode, scaling)
                .map_err(TestError::Display)?;
        }
        Ok(Self {
            monitor,
            original_mode: snap.active_mode,
            target_mode,
            started_at_ms: clock.now_ms(),
            active: true,
        })
    }

    pub fn monitor(&self) -> &MonitorId {
        &self.monitor
    }

    pub fn original_mode(&self) -> DisplayMode {
        self.original_mode
    }

    pub fn target_mode(&self) -> DisplayMode {
        self.target_mode
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Se um jogo iniciar no mesmo monitor durante o teste, o jogo assume e o temporizador antigo nunca restaura por cima.
    pub fn preempt_if_same_monitor(&mut self, game_monitor: &MonitorId) -> bool {
        if self.active && &self.monitor == game_monitor {
            self.active = false;
            return true;
        }
        false
    }

    pub fn cancel(&mut self, display: &mut dyn DisplayAdapter) -> TestOutcome {
        if !self.active {
            return TestOutcome::PreemptedByGame;
        }
        self.active = false;
        self.restore(display)
    }

    pub fn tick(&mut self, display: &mut dyn DisplayAdapter, clock: &dyn Clock) -> TestOutcome {
        if !self.active {
            return TestOutcome::PreemptedByGame;
        }
        let elapsed = clock.now_ms().saturating_sub(self.started_at_ms);
        if elapsed < TEST_DURATION_MS {
            return TestOutcome::Running {
                remaining_ms: TEST_DURATION_MS - elapsed,
            };
        }
        self.active = false;
        self.restore(display)
    }

    fn restore(&self, display: &mut dyn DisplayAdapter) -> TestOutcome {
        match display.apply_mode(&self.monitor, self.original_mode) {
            Ok(()) => match display.read_display(&self.monitor) {
                Ok(snap) if snap.active_mode == self.original_mode => {
                    TestOutcome::Restored(self.original_mode)
                }
                Ok(_) => TestOutcome::RestoreFailed(DisplayError::ApplyFailed(
                    "restauração do teste não confirmada".into(),
                )),
                Err(err) => TestOutcome::RestoreFailed(err),
            },
            Err(err) => TestOutcome::RestoreFailed(err),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::DisplaySnapshot;

    struct ScalingRecorder {
        active: DisplayMode,
        supported: Vec<DisplayMode>,
        calls: Vec<(DisplayMode, ScalingMode)>,
    }

    impl DisplayAdapter for ScalingRecorder {
        fn read_display(&self, monitor: &MonitorId) -> Result<DisplaySnapshot, DisplayError> {
            Ok(DisplaySnapshot {
                monitor: monitor.clone(),
                active_mode: self.active,
                supported_modes: self.supported.clone(),
            })
        }
        fn apply_mode(&mut self, monitor: &MonitorId, mode: DisplayMode) -> Result<(), DisplayError> {
            self.apply_mode_with_scaling(monitor, mode, ScalingMode::DriverDefault)
        }
        fn apply_mode_with_scaling(
            &mut self,
            _monitor: &MonitorId,
            mode: DisplayMode,
            scaling: ScalingMode,
        ) -> Result<(), DisplayError> {
            self.calls.push((mode, scaling));
            self.active = mode;
            Ok(())
        }
    }

    struct FixedClock(u64);
    impl Clock for FixedClock {
        fn now_ms(&self) -> u64 {
            self.0
        }
    }

    #[test]
    fn manual_test_forwards_scaling_mode() {
        let native = DisplayMode::new(2560, 1440, 240);
        let stretched = DisplayMode::new(1440, 1080, 240);
        let mut display = ScalingRecorder {
            active: native,
            supported: vec![native, stretched],
            calls: Vec::new(),
        };
        let mut test = ManualDisplayTest::start_with_scaling(
            MonitorId::new(r"\\.\DISPLAY2"),
            stretched,
            ScalingMode::Stretched,
            false,
            &mut display,
            &FixedClock(0),
        )
        .unwrap();
        assert_eq!(display.calls, vec![(stretched, ScalingMode::Stretched)]);
        let outcome = test.tick(&mut display, &FixedClock(TEST_DURATION_MS));
        assert_eq!(outcome, TestOutcome::Restored(native));
        assert_eq!(display.calls[1], (native, ScalingMode::DriverDefault));
    }
}
