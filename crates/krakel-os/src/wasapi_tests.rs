use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use super::*;

#[derive(Clone, Default)]
struct Counters {
    opens: Rc<Cell<u32>>,
    stops: Rc<Cell<u32>>,
}

struct TestBackend {
    peaks: Rc<RefCell<VecDeque<Result<f32, LoopbackError>>>>,
    stops: Rc<Cell<u32>>,
}

impl LoopbackBackend for TestBackend {
    fn read_peak(&mut self) -> Result<f32, LoopbackError> {
        self.peaks.borrow_mut().pop_front().unwrap_or(Ok(0.0))
    }

    fn stop(&mut self) {
        self.stops.set(self.stops.get() + 1);
    }
}

struct TestFactory {
    counters: Counters,
    open_error: Option<LoopbackError>,
    peaks: Rc<RefCell<VecDeque<Result<f32, LoopbackError>>>>,
}

impl TestFactory {
    fn ok() -> (Self, Counters) {
        let counters = Counters::default();
        let factory = Self {
            counters: counters.clone(),
            open_error: None,
            peaks: Rc::new(RefCell::new(VecDeque::new())),
        };
        (factory, counters)
    }

    fn failing(err: LoopbackError) -> (Self, Counters) {
        let counters = Counters::default();
        let factory = Self {
            counters: counters.clone(),
            open_error: Some(err),
            peaks: Rc::new(RefCell::new(VecDeque::new())),
        };
        (factory, counters)
    }
}

impl LoopbackBackendFactory for TestFactory {
    fn open(&mut self, _target: &str) -> Result<Box<dyn LoopbackBackend>, LoopbackError> {
        self.counters.opens.set(self.counters.opens.get() + 1);
        if let Some(err) = &self.open_error {
            return Err(err.clone());
        }
        Ok(Box::new(TestBackend {
            peaks: Rc::clone(&self.peaks),
            stops: Rc::clone(&self.counters.stops),
        }))
    }
}

fn active() -> LoopbackInputs {
    LoopbackInputs {
        enabled: true,
        ui_active: true,
        target_running: true,
    }
}

#[test]
fn gate_requires_enabled_ui_and_target() {
    let (mut factory, counters) = TestFactory::ok();
    let mut controller = LoopbackController::new();

    let disabled = LoopbackInputs::default();
    assert_eq!(
        controller.update(disabled, &mut factory),
        LoopbackMode::Disabled
    );

    let waiting_ui = LoopbackInputs {
        enabled: true,
        ..LoopbackInputs::default()
    };
    assert_eq!(
        controller.update(waiting_ui, &mut factory),
        LoopbackMode::WaitingForUi
    );

    let waiting_target = LoopbackInputs {
        enabled: true,
        ui_active: true,
        target_running: false,
    };
    assert_eq!(
        controller.update(waiting_target, &mut factory),
        LoopbackMode::WaitingForTarget
    );
    assert_eq!(counters.opens.get(), 0);
    assert_eq!(
        controller.update(active(), &mut factory),
        LoopbackMode::Active
    );
    assert!(controller.is_capturing());
    assert_eq!(counters.opens.get(), 1);
    assert_eq!(
        controller.update(active(), &mut factory),
        LoopbackMode::Active
    );
    assert_eq!(counters.opens.get(), 1);
}

#[test]
fn tray_suspend_tears_down_backend_and_reopens_on_return() {
    let (mut factory, counters) = TestFactory::ok();
    let mut controller = LoopbackController::new();

    assert_eq!(
        controller.update(active(), &mut factory),
        LoopbackMode::Active
    );
    assert_eq!(counters.stops.get(), 0);

    let tray = LoopbackInputs {
        enabled: true,
        ui_active: false,
        target_running: true,
    };
    assert_eq!(
        controller.update(tray, &mut factory),
        LoopbackMode::WaitingForUi
    );
    assert!(!controller.is_capturing());
    assert_eq!(counters.stops.get(), 1);
    assert!(controller.poll_peak().is_none());

    controller.suspend();
    assert_eq!(counters.stops.get(), 1);

    assert_eq!(
        controller.update(active(), &mut factory),
        LoopbackMode::Active
    );
    assert_eq!(counters.opens.get(), 2);
    assert_eq!(counters.stops.get(), 1);
}

#[test]
fn process_exit_releases_backend_without_error() {
    let (mut factory, counters) = TestFactory::ok();
    let mut controller = LoopbackController::new();
    controller.update(active(), &mut factory);
    let gone = LoopbackInputs {
        enabled: true,
        ui_active: true,
        target_running: false,
    };
    assert_eq!(
        controller.update(gone, &mut factory),
        LoopbackMode::WaitingForTarget
    );
    assert_eq!(counters.stops.get(), 1);
    assert!(!controller.is_capturing());
}

#[test]
fn poll_peak_smooths_and_decays() {
    let (mut factory, counters) = TestFactory::ok();
    factory
        .peaks
        .borrow_mut()
        .extend([Ok(1.0), Ok(0.0), Ok(0.0)]);
    let mut controller = LoopbackController::with_release_factor(0.5);
    controller.update(active(), &mut factory);

    let first = controller.poll_peak().expect("frame");
    assert_eq!(
        first,
        MeterFrame {
            peak: 1.0,
            level: 1.0
        }
    );

    let second = controller.poll_peak().expect("frame");
    assert_eq!(
        second,
        MeterFrame {
            peak: 0.5,
            level: 0.5
        }
    );

    let third = controller.poll_peak().expect("frame");
    assert_eq!(
        third,
        MeterFrame {
            peak: 0.25,
            level: 0.25
        }
    );

    let suspended = LoopbackInputs {
        enabled: true,
        ui_active: false,
        target_running: true,
    };
    controller.update(suspended, &mut factory);
    assert_eq!(
        controller.smoother().frame(),
        MeterFrame {
            peak: 0.0,
            level: 0.0
        }
    );
    assert_eq!(counters.stops.get(), 1);
}

#[test]
fn read_failure_tears_down_and_retries_then_degrades() {
    let (mut factory, counters) = TestFactory::ok();
    factory.peaks.borrow_mut().extend([
        Err(LoopbackError::ReadFailed("device removed".into())),
        Err(LoopbackError::ReadFailed("device removed".into())),
        Err(LoopbackError::ReadFailed("device removed".into())),
    ]);
    let mut controller = LoopbackController::new();

    assert_eq!(
        controller.update(active(), &mut factory),
        LoopbackMode::Active
    );
    assert!(controller.poll_peak().is_none());
    assert_eq!(controller.mode(), LoopbackMode::Retrying);
    assert_eq!(counters.stops.get(), 1);

    assert_eq!(
        controller.update(active(), &mut factory),
        LoopbackMode::Active
    );
    assert!(controller.poll_peak().is_none());
    assert_eq!(controller.mode(), LoopbackMode::Retrying);

    assert_eq!(
        controller.update(active(), &mut factory),
        LoopbackMode::Active
    );
    assert!(controller.poll_peak().is_none());
    assert_eq!(controller.mode(), LoopbackMode::Unsupported);

    let opens = counters.opens.get();
    assert_eq!(
        controller.update(active(), &mut factory),
        LoopbackMode::Unsupported
    );
    assert_eq!(counters.opens.get(), opens);
}

#[test]
fn unsupported_backend_stays_idle_until_feature_disabled() {
    let (mut factory, counters) = TestFactory::failing(LoopbackError::UnsupportedPlatform);
    let mut controller = LoopbackController::new();

    assert_eq!(
        controller.update(active(), &mut factory),
        LoopbackMode::Unsupported
    );
    assert_eq!(counters.opens.get(), 1);

    assert_eq!(
        controller.update(active(), &mut factory),
        LoopbackMode::Unsupported
    );
    assert_eq!(counters.opens.get(), 1);

    controller.update(LoopbackInputs::default(), &mut factory);
    assert_eq!(controller.mode(), LoopbackMode::Disabled);
    assert_eq!(
        controller.update(active(), &mut factory),
        LoopbackMode::Unsupported
    );
    assert_eq!(counters.opens.get(), 2);
}

#[test]
fn smoother_sanitizes_invalid_samples() {
    let mut smoother = MeterSmoother::new(0.5);
    assert_eq!(
        smoother.push(f32::NAN),
        MeterFrame {
            peak: 0.0,
            level: 0.0
        }
    );
    assert_eq!(
        smoother.push(2.0),
        MeterFrame {
            peak: 1.0,
            level: 1.0
        }
    );
    assert_eq!(
        smoother.push(-1.0),
        MeterFrame {
            peak: 0.5,
            level: 0.5
        }
    );
}

#[test]
fn tasklist_parser_extracts_image_names() {
    let csv = "INFO: No tasks are running which match the specified criteria.\r\n\
               \"soloist.exe\",\"4321\",\"Console\",\"1\",\"48,000 K\"\r\n\
               \"Spotify.exe\",\"100\",\"Console\",\"1\",\"90,000 K\"\r\n\
               \"soloist.exe\",\"4322\",\"Console\",\"1\",\"48,000 K\"\r\n";
    let names = parse_tasklist_processes(csv);
    assert_eq!(names, vec!["soloist.exe", "spotify.exe"]);
    assert!(tasklist_contains_process(csv, "Soloist.exe"));
    assert!(!tasklist_contains_process(csv, "discord.exe"));
    assert!(!tasklist_contains_process(csv, " "));
}

#[test]
#[ignore = "requires live Windows WASAPI endpoint and running soloist.exe"]
fn live_wasapi_loopback_smoke() {
    let mut factory = PlatformLoopbackFactory;
    let mut controller = LoopbackController::new();
    let inputs = LoopbackInputs {
        enabled: true,
        ui_active: true,
        target_running: soloist_process_running(),
    };
    let mode = controller.update(inputs, &mut factory);
    if mode == LoopbackMode::Active {
        let frame = controller.poll_peak().expect("live meter frame");
        assert!((0.0..=1.0).contains(&frame.peak));
        assert!((0.0..=1.0).contains(&frame.level));
    } else {
        assert_eq!(mode, LoopbackMode::Unsupported);
    }
}
