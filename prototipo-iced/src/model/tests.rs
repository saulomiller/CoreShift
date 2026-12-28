use super::{Accent, Demo, Field, MODES, MONITORS, Msg::*, RETURNS};

#[test]
fn accent_changes_do_not_affect_the_session() {
    let mut demo = Demo::default();
    demo.change(Play);
    let mode = demo.display();
    for accent in [Accent::Gray, Accent::Blue, Accent::Iris, Accent::Violet] {
        demo.change(SetAccent(accent));
        assert_eq!(demo.appearance.accent, accent);
        assert!(demo.active());
        assert_eq!(demo.display(), mode);
    }
    demo.change(Reset);
    assert!(!demo.active());
    assert_eq!(demo.appearance.accent, Accent::Violet);
}

#[test]
fn search_matches_names_and_executables() {
    let demo = Demo::default();
    let selected = &demo.profiles[0];
    assert!(selected.matches(""));
    assert!(selected.matches("counter"));
    assert!(selected.matches("cs2.exe"));
    assert!(!selected.matches("javaw"));
}

#[test]
fn form_keeps_long_input_until_the_user_corrects_it() {
    let mut demo = Demo::default();
    demo.change(Edit(true));
    let long = "Á".repeat(27);
    demo.change(Name(long.clone()));
    demo.change(Exe("perfil.exe".into()));
    demo.change(Save);
    let form = demo.form.as_ref().unwrap();
    assert!(form.name_invalid() && !form.error.is_empty());
    assert_eq!(form.name, long);
    demo.change(Name("Meu perfil".into()));
    let exe = format!("{}.exe", "a".repeat(35));
    demo.change(Exe(exe.clone()));
    demo.change(Save);
    let form = demo.form.as_ref().unwrap();
    assert!(!form.name_invalid() && !form.error.is_empty());
    assert_eq!(form.exe, exe);
    demo.change(Exe("perfil.exe".into()));
    demo.change(Save);
    assert!(demo.form.is_none());
}

#[test]
fn session_survives_focus_change_and_second_instance() {
    let mut app = Demo::default();
    let original = app.display();
    app.change(Play);
    let applied = app.display();
    assert_ne!(applied, original);
    app.change(Another);
    app.change(Focus);
    assert!(!app.session.as_ref().unwrap().focused);
    assert_eq!(app.display(), applied);
    app.change(Set(Field::Mode, MODES[4]));
    app.change(CloseOne);
    assert_eq!(app.session.as_ref().unwrap().count, 1);
    assert_eq!(app.display(), applied);
    app.change(CloseOne);
    assert_eq!(app.display(), original);
    assert!(app.listening && app.session.is_none());
    app.change(Play);
    assert_eq!(app.display(), "1280 × 960 · 200 Hz");
    app.change(Finish);
    assert_eq!(app.display(), original);
}

#[test]
fn return_uses_the_monitor_and_mode_captured_at_start() {
    let mut app = Demo::default();
    let main = app.display();
    app.change(Set(Field::Monitor, MONITORS[1]));
    app.change(Set(Field::Return, RETURNS[1]));
    app.change(Play);
    app.change(Set(Field::Monitor, MONITORS[0]));
    app.change(Set(Field::Return, RETURNS[2]));
    app.change(Finish);
    assert_eq!(app.desktop[0], main);
    assert_eq!(app.desktop[1], RETURNS[1]);
}

#[test]
fn disabled_video_leaves_the_desktop_untouched() {
    let mut app = Demo::default();
    let original = app.display();
    app.change(Switch(false));
    app.change(Set(Field::Return, RETURNS[2]));
    app.change(Play);
    assert_eq!(app.display(), original);
    app.change(Monitor(false));
    app.change(Play);
    assert!(app.session.is_none());
    assert_eq!(app.display(), original);
}

#[test]
fn unknown_is_distinct_from_both_switch_positions() {
    for position in [true, false] {
        let mut app = Demo::default();
        assert_eq!(app.system[1], None);
        app.change(Option(1, position));
        assert_eq!(app.system[1], Some(position));
        app.change(RestoreSystem);
        assert_eq!(app.system[1], None);
    }
}

#[test]
fn profile_form_rejects_duplicates_and_allows_recovery_from_an_empty_list() {
    let mut app = Demo::default();
    app.change(Edit(true));
    app.change(Name("Outro jogo".into()));
    app.change(Exe("CS2.EXE".into()));
    app.change(Save);
    assert!(!app.form.as_ref().unwrap().error.is_empty());
    app.change(Cancel);
    while !app.profiles.is_empty() {
        app.change(Edit(false));
        app.change(Remove);
        app.change(ConfirmRemove);
    }
    assert!(!app.listening);
    app.change(Edit(true));
    app.change(Name("Teste".into()));
    app.change(Exe("teste.exe".into()));
    app.change(Save);
    assert_eq!(app.profiles[app.current].name, "Teste");
    app.change(Monitor(true));
    app.change(Play);
    assert!(app.active());
}

#[test]
fn deleting_another_profile_preserves_the_running_game() {
    let mut app = Demo::default();
    app.change(Pick(1));
    app.change(Play);
    app.change(Pick(0));
    app.change(Edit(false));
    app.change(Remove);
    app.change(Cancel);
    assert!(!app.form.as_ref().unwrap().confirm);
    app.change(Remove);
    app.change(ConfirmRemove);
    assert!(app.active());
    assert_eq!(app.profiles[app.current].name, "VALORANT");
}
