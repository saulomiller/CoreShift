use super::*;
use crate::model::{Demo, Field, MONITORS, Msg};
use coreshift_core::{profiles::MonitorInfo, resources::PowerPlanInfo};

const MAIN: &str = r"\\.\DISPLAY2";
const OTHER: &str = r"\\.\DISPLAY1";
const CUSTOM: &str = "12345678-1234-1234-1234-123456789abc";
fn screens() -> Hardware {
    let wide = DisplayMode::new(3440, 1440, 165);
    let secondary = DisplayMode::new(1920, 1080, 60);
    Hardware::new(
        vec![
            MonitorInfo {
                id: MonitorId::new(MAIN),
                friendly_name: "Ultrawide".into(),
                is_primary: true,
                active_mode: wide,
                persistent_mode: None,
                supported_modes: vec![
                    wide,
                    DisplayMode::new(3440, 1440, 120),
                    wide,
                    DisplayMode::new(2560, 1440, 540),
                ],
            },
            MonitorInfo {
                id: MonitorId::new(OTHER),
                friendly_name: String::new(),
                is_primary: false,
                active_mode: secondary,
                persistent_mode: None,
                supported_modes: vec![secondary],
            },
        ],
        Vec::new(),
    )
}

#[test]
fn primary_can_be_display2_and_refresh_depends_on_screen_and_size() {
    let hw = screens();
    let mut p = Demo::default().profiles.remove(0);
    hw.adjust(&mut p, true);
    assert_eq!(hw.monitor_id(p.screen), Some(MonitorId::new(MAIN)));
    assert_eq!(
        hw.selected(Field::Monitor, p.screen),
        "Principal · Ultrawide"
    );
    assert_eq!(hw.choices(&p, Field::Rate), ["165 Hz", "120 Hz"]);
    assert_eq!(
        hw.choices(&p, Field::Return),
        [
            RETURNS[0],
            "3440 × 1440 · 165 Hz",
            "3440 × 1440 · 120 Hz",
            "2560 × 1440 · 540 Hz"
        ]
    );
    p.mode = "2560 × 1440";
    p.back = "5120 × 1440 · 480 Hz";
    hw.adjust(&mut p, false);
    assert_eq!(p.rate, "540 Hz");
    assert_eq!(p.back, "5120 × 1440 · 480 Hz");
    p.screen = hw.key(Field::Monitor, hw.choices(&p, Field::Monitor)[1]);
    assert_eq!(p.screen, OTHER);
    assert_eq!(hw.monitor_id(MONITORS[1]), hw.monitor_id(p.screen));
    hw.adjust(&mut p, false);
    assert_eq!((p.mode, p.rate), ("1920 × 1080", "60 Hz"));
    let engine = LiveEngine {
        hardware: hw,
        ..Default::default()
    };
    let id = LiveEngine::profile_id_for(&p);
    let catalog = engine.build_catalog(&[p]);
    assert_eq!(
        catalog.get(&id).unwrap().video.monitor,
        MonitorId::new(OTHER)
    );
}

#[test]
fn plans_with_same_name_keep_their_own_guid_and_missing_is_not_applied() {
    let hw = Hardware::new(
        Vec::new(),
        [CUSTOM, "12345678-1234-1234-1234-123456789abd"]
            .map(|guid| PowerPlanInfo {
                guid: guid.into(),
                name: "Ryzen".into(),
            })
            .to_vec(),
    );
    let choices = hw.choices(&Demo::default().profiles[0], Field::Energy);
    assert_eq!(choices, ["Manter", "Ryzen", "Ryzen (2)"]);
    assert_eq!(hw.power_target(choices[0]), None);
    assert_eq!(
        hw.power_target(hw.key(Field::Energy, choices[1]))
            .as_deref(),
        Some(CUSTOM)
    );
    assert_ne!(hw.key(Field::Energy, choices[2]), CUSTOM);
    assert_eq!(screens().power_target(CUSTOM), None);
}

#[test]
fn disconnected_profile_roundtrips_and_legacy_defaults_to_driver() {
    let path = env::temp_dir().join(format!(
        "coreshift-portability-{}-{}.ini",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::write(&path,format!(concat!(
        "profile=Teste|a.exe|Monitor principal|3440 × 1440|165 Hz|Restaurar modo anterior|Manter|Manter|Equilibrado|true|false\n",
        "profile=Outro|b.exe|\\\\.\\DISPLAY9|5120 × 1440|480 Hz|3840 × 2160 · 120 Hz|Manter|Manter|{}|true|false|Esticado (Tela cheia)\n"),CUSTOM)).unwrap();
    let profiles = load_profiles_from_disk(&path).unwrap();
    write_profiles(&path, &profiles).unwrap();
    let profiles = load_profiles_from_disk(&path).unwrap();
    fs::remove_file(path).unwrap();
    let engine = LiveEngine {
        hardware: screens(),
        ..Default::default()
    };
    let catalog = engine.build_catalog(&profiles);
    assert_eq!(
        catalog
            .get(&LiveEngine::profile_id_for(&profiles[0]))
            .unwrap()
            .video
            .scaling,
        ScalingMode::DriverDefault
    );
    assert_eq!(profiles[0].energy, "381b4222-f694-41f0-9685-ff5bb260df2e");
    assert!(catalog.get(&LiveEngine::profile_id_for(&profiles[1])).is_none());
    let p = &profiles[1];
    assert_eq!(
        (p.screen, p.mode, p.rate, p.back, p.energy),
        (
            r"\\.\DISPLAY9",
            "5120 × 1440",
            "480 Hz",
            "3840 × 2160 · 120 Hz",
            CUSTOM
        )
    );
    assert_eq!(parse_scaling(p.scaling), ScalingMode::Stretched);
}

#[test]
fn new_profiles_respect_driver_and_existing_power_plan() {
    let mut demo = Demo::default();
    demo.change(Msg::Edit(true));
    demo.change(Msg::Name("Teste de vídeo".into()));
    demo.change(Msg::Exe("portabilidade.exe".into()));
    demo.change(Msg::Save);
    let p = &demo.profiles[demo.current];
    assert_eq!(p.exe, "portabilidade.exe");
    assert_eq!(
        (p.energy, p.scaling, p.resolution),
        ("Manter", "Padrão do driver", false)
    );
}

#[test]
fn malformed_modes_do_not_turn_into_an_unrequested_resolution() {
    assert_eq!(parse_mode_strings("?", "165 Hz"), None);
    assert_eq!(parse_mode_strings("1920 × 1080", "?"), None);
    assert_eq!(parse_mode_strings("1920 × 1080", "1 Hz"), None);
}
