use iced::Color;
use iced::widget::svg;
use iced::widget::svg::Handle;

pub fn icon<'a>(name: &str, n: f32, tint: Color) -> svg::Svg<'a> {
    // O SVG é montado na compilação, inclusive nos ciclos de redimensionamento.
    macro_rules! glyph {
        ($d:literal) => { glyph!($d, "none") };
        ($d:literal, $fill:literal) => {
            concat!(r#"<svg width="24" height="24" viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><path d=""#,$d,r#"" stroke="white" stroke-width="1.85" fill=""#,$fill,r#"" stroke-linecap="round" stroke-linejoin="round"/></svg>"#)
        };
    }
    let raw = match name {
        "pad" => glyph!(
            "M8 6h8q4 0 5 6l1 5q-1 4-4 1l-3-3H9l-3 3q-3 3-4-1l1-5q1-6 5-6Z M6 11h4m-2-2v4m7-1h.2m2-2h.2"
        ),
        "settings" => glyph!(
            "M9.6 3 10 1.9h4l.7 2.4 2.2 1.3 2.4-.6 2 3.4-1.7 1.9v3.4l1.7 1.9-2 3.4-2.4-.6-2.2 1.3-.7 2.4h-4l-.7-2.4-2.2-1.3-2.4.6-2-3.4 1.7-1.9v-3.4L2.7 8.4l2-3.4 2.4.6 2.2-1.3Z M15.6 12a3.6 3.6 0 1 1-7.2 0 3.6 3.6 0 1 1 7.2 0"
        ),
        "monitor" => glyph!("M4 4h16q2 0 2 2v9q0 2-2 2H4q-2 0-2-2V6q0-2 2-2Z M12 17v4m-4 0h8"),
        "cpu" => glyph!(
            "M6 5h12q1 0 1 1v12q0 1-1 1H6q-1 0-1-1V6q0-1 1-1Z M9 9h6v6H9Z M9 2v3m6-3v3M9 19v3m6-3v3M2 9h3m-3 6h3m14-6h3m-3 6h3"
        ),
        "globe" => {
            glyph!("M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0 M2 12h20 M12 2q-9 10 0 20 9-10 0-20Z")
        }
        "refresh" => glyph!("M21 10a9 9 0 0 0-15-5L3 8M3 3v5h5M3 14a9 9 0 0 0 15 5l3-3m0 5v-5h-5"),
        "flask" => glyph!("M9 3h6m-5 0v6L4 19q-1 2 2 2h12q3 0 2-2L14 9V3M8 13h8"),
        "menu" => glyph!("M3 5h18M3 12h18M3 19h18"),
        "download" => glyph!("M12 2v13m-5-5 5 5 5-5M3 15v5h18v-5"),
        "plus" => glyph!("M5 12h14M12 5v14"),
        "minus" => glyph!("M5 12h14"),
        "play" => glyph!("M6 4v16l13-8Z", "white"),
        "stop" => glyph!("M5 5h14v14H5Z", "white"),
        "pulse" => glyph!("M2 12h5l3-9 4 18 3-9h5"),
        "x" => glyph!("M5 5l14 14M5 19 19 5"),
        "check" => glyph!("M4 12l5 5L20 6"),
        "edit" => glyph!("M14 5l5 5M4 16l13-13q1-1 2 0l2 2q1 1 0 2L8 20l-5 1Z"),
        "back" => glyph!("M10 5l-7 7 7 7M3 12h18"),
        "down" => glyph!("M5 9l7 7 7-7"),
        "keyboard" => glyph!(
            "M3 5h18q1 0 1 1v12q0 1-1 1H3q-1 0-1-1V6q0-1 1-1Z M6 9h.1M10 9h.1M14 9h.1M18 9h.1M6 12h.1M10 12h.1M14 12h.1M18 12h.1M9 15h6"
        ),
        "folder" => glyph!("M2 6q0-2 2-2h5l3 3h8q2 0 2 2v9q0 2-2 2H4q-2 0-2-2Z"),
        "bolt" => glyph!("M13 2 4 14h7l-1 8 10-13h-8Z"),
        "arrow" => glyph!("M9 6l6 6-6 6"),
        "grid" => glyph!("M3 3h7v7H3ZM14 3h7v7h-7ZM3 14h7v7H3ZM14 14h7v7h-7Z"),
        "trash" => glyph!("M3 6h18M9 6V3h6v3m-9 0 1 15h10l1-15m-8 4v7m4-7v7"),
        "info" => glyph!("M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0 M12 11v5m0-9v.2"),
        "win-min" => concat!(
            r#"<svg width="24" height="24" viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><path d="M5 12h14" stroke="white" stroke-width="1.65" fill="none" stroke-linecap="round"/></svg>"#
        ),
        "win-max" => concat!(
            r#"<svg width="24" height="24" viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><rect x="5" y="5" width="14" height="14" rx="1.6" stroke="white" stroke-width="1.65" fill="none"/></svg>"#
        ),
        "win-restore" => concat!(
            r#"<svg width="24" height="24" viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><rect x="4.5" y="8" width="11.5" height="11.5" rx="1.4" stroke="white" stroke-width="1.6" fill="none"/><path d="M8.5 8V6a1.4 1.4 0 0 1 1.4-1.4H18a1.4 1.4 0 0 1 1.4 1.4v8.1a1.4 1.4 0 0 1-1.4 1.4h-2" stroke="white" stroke-width="1.6" fill="none" stroke-linecap="round"/></svg>"#
        ),
        "win-close" => concat!(
            r#"<svg width="24" height="24" viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><path d="M6 6l12 12M18 6 6 18" stroke="white" stroke-width="1.65" fill="none" stroke-linecap="round"/></svg>"#
        ),
        _ => glyph!("M16.5 16.5 21 21M18 10.5a7.5 7.5 0 1 1-15 0 7.5 7.5 0 1 1 15 0"),
    };
    svg(Handle::from_memory(raw.as_bytes()))
        .width(n)
        .height(n)
        .style(move |_, _| svg::Style { color: Some(tint) })
}

pub fn logo_arc() -> svg::Svg<'static> {
    svg(Handle::from_memory(
        br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40" fill="none"><path d="M29.8 11.4C27.3 8.7 23.8 7 19.8 7C12.5 7 6.5 12.8 6.5 20C6.5 27.2 12.5 33 19.8 33C23.8 33 27.3 31.3 29.8 28.6" stroke="#f2f2f2" stroke-width="4.6" stroke-linecap="round"/></svg>"##
            .as_slice(),
    ))
    .width(36)
    .height(36)
}
