use super::*;

fn apps(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

fn config(apps_list: &[&str], hold_ms: u64, release_ms: u64) -> DuckConfig {
    DuckConfig {
        enabled: true,
        trigger_apps: apps(apps_list),
        action: DuckAction::Duck {
            level_percent: DEFAULT_DUCK_PERCENT,
        },
        hold_ms,
        release_ms,
    }
}

#[test]
fn defaults_use_18_percent_duck_with_hysteresis() {
    let default = DuckConfig::default();
    assert_eq!(DEFAULT_DUCK_PERCENT, 18);
    assert!((15..=20).contains(&DEFAULT_DUCK_PERCENT));
    assert_eq!(
        default.action,
        DuckAction::Duck {
            level_percent: DEFAULT_DUCK_PERCENT
        }
    );
    const {
        assert!(DEFAULT_HOLD_MS > 0);
        assert!(DEFAULT_RELEASE_MS > DEFAULT_HOLD_MS);
    };
    assert!(!default.enabled);
}

#[test]
fn holds_before_ducking_then_scales_volume() {
    let mut duck = AutoDuckController::new(config(&["discord.exe"], 400, 1200));
    let discord = apps(&["Discord.exe"]);

    let status = duck.update(0, &discord);
    assert_eq!(status.phase, DuckPhase::Holding);
    assert_eq!(status.action, None);
    assert_eq!(duck.apply_volume(100), 100);

    let status = duck.update(399, &discord);
    assert_eq!(status.phase, DuckPhase::Holding);
    assert_eq!(duck.apply_volume(40), 40);

    let status = duck.update(400, &discord);
    assert_eq!(status.phase, DuckPhase::Engaged);
    assert_eq!(
        status.action,
        Some(DuckAction::Duck {
            level_percent: DEFAULT_DUCK_PERCENT
        })
    );
    assert_eq!(status.matched_process.as_deref(), Some("discord.exe"));
    assert_eq!(duck.apply_volume(100), 18);
    assert_eq!(duck.apply_volume(40), 7);
    assert!(!duck.is_playback_paused());
}

#[test]
fn blip_during_hold_does_not_engage() {
    let mut duck = AutoDuckController::new(config(&["discord.exe"], 400, 1200));
    let discord = apps(&["discord.exe"]);

    assert_eq!(duck.update(0, &discord).phase, DuckPhase::Holding);
    let idle = duck.update(100, &apps(&["explorer.exe"]));
    assert_eq!(idle.phase, DuckPhase::Idle);
    assert_eq!(idle.action, None);

    assert_eq!(duck.update(200, &discord).phase, DuckPhase::Holding);
    assert_eq!(duck.update(500, &discord).phase, DuckPhase::Holding);
    assert_eq!(duck.update(600, &discord).phase, DuckPhase::Engaged);
}

#[test]
fn release_hysteresis_keeps_duck_until_gone_long_enough() {
    let mut duck = AutoDuckController::new(config(&["discord.exe"], 0, 1200));
    let discord = apps(&["discord.exe"]);
    let quiet = apps(&["explorer.exe"]);

    assert_eq!(duck.update(0, &discord).phase, DuckPhase::Engaged);

    let releasing = duck.update(100, &quiet);
    assert_eq!(releasing.phase, DuckPhase::Releasing);
    assert!(releasing.action.is_some());
    assert_eq!(duck.apply_volume(100), 18);

    let retriggered = duck.update(500, &discord);
    assert_eq!(retriggered.phase, DuckPhase::Engaged);

    assert_eq!(duck.update(600, &quiet).phase, DuckPhase::Releasing);
    assert_eq!(duck.update(1699, &quiet).phase, DuckPhase::Releasing);
    let idle = duck.update(1700, &quiet);
    assert_eq!(idle.phase, DuckPhase::Idle);
    assert_eq!(idle.action, None);
    assert_eq!(idle.matched_process, None);
    assert_eq!(duck.apply_volume(100), 100);
}

#[test]
fn auto_pause_action_pauses_without_changing_volume() {
    let mut config = config(&["chrome.exe"], 0, 300);
    config.action = DuckAction::Pause;
    let mut duck = AutoDuckController::new(config);

    let status = duck.update(10, &apps(&["chrome.exe"]));
    assert_eq!(status.phase, DuckPhase::Engaged);
    assert_eq!(status.action, Some(DuckAction::Pause));
    assert!(duck.is_playback_paused());
    assert_eq!(duck.apply_volume(40), 40);

    assert_eq!(
        duck.update(50, &apps(&["explorer.exe"])).phase,
        DuckPhase::Releasing
    );
    assert!(duck.is_playback_paused());
    let idle = duck.update(350, &apps(&["explorer.exe"]));
    assert_eq!(idle.phase, DuckPhase::Idle);
    assert!(!duck.is_playback_paused());
}

#[test]
fn matches_case_paths_and_optional_exe_suffix() {
    let mut duck = AutoDuckController::new(config(&["Discord", "chrome.exe"], 0, 100));
    let active = apps(&[
        r"C:\Program Files\Google\Chrome\chrome.exe",
        r"C:\Users\me\AppData\Local\Discord\Discord.EXE",
    ]);
    let status = duck.update(0, &active);
    assert_eq!(status.phase, DuckPhase::Engaged);
    assert_eq!(status.matched_process.as_deref(), Some("discord.exe"));
}

#[test]
fn ignores_self_processes_and_disabled_configs() {
    let mut duck = AutoDuckController::new(config(&["krakel.exe", "soloist.exe"], 0, 0));
    let active = apps(&["krakel.exe", "soloist.exe"]);
    assert_eq!(duck.update(0, &active).phase, DuckPhase::Idle);

    let mut disabled = config(&["discord.exe"], 0, 0);
    disabled.enabled = false;
    let mut duck = AutoDuckController::new(disabled);
    let status = duck.update(0, &apps(&["discord.exe"]));
    assert_eq!(status.phase, DuckPhase::Idle);
    assert_eq!(status.action, None);
    assert_eq!(duck.apply_volume(40), 40);
}

#[test]
fn from_app_names_enables_only_with_real_triggers() {
    assert!(!DuckConfig::from_app_names(&[]).enabled);
    assert!(!DuckConfig::from_app_names(&apps(&[" ", "krakel.exe"])).enabled);
    let built = DuckConfig::from_app_names(&apps(&["discord", "Discord.exe", "chrome"]));
    assert!(built.enabled);
    assert_eq!(
        built.normalized_triggers(),
        vec!["discord.exe", "chrome.exe"]
    );
}

#[test]
fn ducked_volume_clamps_and_rounds_down() {
    assert_eq!(ducked_volume(100, 18), 18);
    assert_eq!(ducked_volume(40, 18), 7);
    assert_eq!(ducked_volume(40, 100), 40);
    assert_eq!(ducked_volume(40, 0), 0);
    assert_eq!(ducked_volume(200, 18), 18);
    assert_eq!(ducked_volume(40, 200), 40);
}

#[test]
fn clock_rollback_does_not_panic_or_stick() {
    let mut duck = AutoDuckController::new(config(&["discord.exe"], 0, 100));
    let discord = apps(&["discord.exe"]);
    let quiet = apps(&["explorer.exe"]);

    assert_eq!(duck.update(1000, &discord).phase, DuckPhase::Engaged);
    assert_eq!(duck.update(500, &discord).phase, DuckPhase::Engaged);
    assert_eq!(duck.update(550, &quiet).phase, DuckPhase::Releasing);
    assert_eq!(duck.update(700, &quiet).phase, DuckPhase::Idle);
}
