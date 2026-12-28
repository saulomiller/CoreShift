use crate::{art::*, model::*};
use iced::{
    Alignment::Center,
    Border, Color, Element, Fill, Font, font,
    widget::{
        self as w, button, column, container, row, scrollable, space, stack, text,
        text_input,
    },
};
use iced::{Theme, color};
pub type El<'a> = Element<'a, Msg>;
pub const BG: Color = color!(0x111111);
const PANEL: Color = color!(0x090909);
const FIELD: Color = color!(0x1d1d21);
const EDGE: Color = color!(0x2a2a30);
const WHITE: Color = color!(0xf5f5f7);
const FADE: Color = color!(0xa1a1aa);
const MUTED: Color = color!(0x82828c);
const BRIGHT: Color = color!(0xe4e4e7);
const SELECTION: Color = color!(0x383840);
const RADIUS: f32 = 9.;

impl Accent {
    const ALL: [Self; 4] = [Self::Gray, Self::Blue, Self::Iris, Self::Violet];
    fn name(self) -> Label {
        match self {
            Self::Gray => "Cinza",
            Self::Blue => "Azul",
            Self::Iris => "Íris",
            Self::Violet => "Violeta",
        }
    }
    fn color(self) -> Color {
        match self {
            Self::Gray => BRIGHT,
            Self::Blue => color!(0x77baff),
            Self::Violet => color!(0xbc92ff),
            // Interpolação sRGB em 1/φ entre o azul e o violeta.
            Self::Iris => mix(Self::Blue.color(), Self::Violet.color(), 0.618034),
        }
    }
}
fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::from_rgb(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
    )
}

#[cfg(test)]
#[test]
fn accents_work_on_dark_surfaces() {
    let lightness = |color: Color| {
        let [r, g, b, _] = color.into_linear();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let mut app = Interface::default();
    assert_eq!(
        app.theme().palette().primary.into_rgba8(),
        [162, 161, 255, 255]
    );
    for tint in Accent::ALL {
        app.demo.change(Msg::SetAccent(tint));
        let color = app.theme().palette().primary;
        assert_eq!(color, tint.color());
        for background in [INK, BG, FIELD, mix(PANEL, color, 0.115)] {
            assert!((lightness(color) + 0.05) / (lightness(background) + 0.05) >= 4.5);
        }
    }
}

const INK: Color = color!(0x111111);

const CLEAR: Color = Color::TRANSPARENT;
const OUTLINE: Color = color!(0x585862);
pub const FONTS: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/PlusJakartaSans-Regular.ttf"),
    include_bytes!("../assets/fonts/PlusJakartaSans-Medium.ttf"),
    include_bytes!("../assets/fonts/PlusJakartaSans-SemiBold.ttf"),
    include_bytes!("../assets/fonts/PlusJakartaSans-Bold.ttf"),
];
pub const FONT: Font = Font::with_name("Plus Jakarta Sans");
fn font_w(w: font::Weight) -> Font {
    Font { weight: w, ..FONT }
}
fn label<'a>(s: impl text::IntoFragment<'a>, size: u32, col: Color) -> w::Text<'a> {
    text(s).size(size).line_height(1.42).color(col)
}
fn medium<'a>(s: impl text::IntoFragment<'a>, size: u32, col: Color) -> w::Text<'a> {
    text(s)
        .font(font_w(font::Weight::Medium))
        .size(size)
        .line_height(1.32)
        .color(col)
}
fn bold<'a>(s: impl text::IntoFragment<'a>, size: u32, col: Color) -> w::Text<'a> {
    text(s)
        .font(font_w(font::Weight::Semibold))
        .size(size)
        .line_height(1.26)
        .color(col)
}
fn heading<'a>(s: impl text::IntoFragment<'a>, size: u32, col: Color) -> w::Text<'a> {
    text(s)
        .font(font_w(font::Weight::Bold))
        .size(size)
        .line_height(1.18)
        .color(col)
}
fn border(c: Color, r: f32) -> Border {
    Border {
        color: c,
        width: 1.,
        radius: r.into(),
    }
}
fn panel(c: Color, edge: Color, r: f32) -> container::Style {
    container::Style {
        background: Some(c.into()),
        border: border(edge, r),
        ..Default::default()
    }
}
fn divider<'a>() -> El<'a> {
    container(space().height(1))
        .width(Fill)
        .style(|_| container::Style::default().background(EDGE))
        .into()
}
fn gap<'a>() -> El<'a> {
    space().width(Fill).into()
}
fn line<'a>(key: &str, title: &'a str) -> El<'a> {
    row![icon(key, 15., MUTED), bold(title, 13, FADE)]
        .align_y(Center)
        .spacing(8)
        .into()
}
fn switch<'a>(on: bool, msg: impl Fn(bool) -> Msg + 'a, animate: bool) -> El<'a> {
    crate::motion::toggle(on, msg, animate)
}
fn field<'a>(prompt: &str, value: &str, on: fn(String) -> Msg) -> w::TextInput<'a, Msg> {
    text_input(prompt, value)
        .on_input(on)
        .font(font_w(font::Weight::Medium))
        .size(14)
        .padding([10, 13])
        .style(|theme: &Theme, st| text_input::Style {
            background: FIELD.into(),
            border: border(
                if matches!(st, text_input::Status::Focused { .. }) {
                    theme.palette().primary
                } else {
                    EDGE
                },
                RADIUS,
            ),
            icon: MUTED,
            placeholder: MUTED,
            value: WHITE,
            selection: color!(0x484852),
        })
}
fn select<'a>(
    val: Label,
    choices: std::borrow::Cow<'a, [Label]>,
    field: Field,
    animate: bool,
    tips: bool,
) -> El<'a> {
    if choices.len() <= 1 {
        let display = choices.first().copied().unwrap_or(val);
        let static_field: El<'a> = container(medium(display, 14, FADE))
            .padding([9, 13])
            .width(Fill)
            .style(|_| panel(color!(0x161619), color!(0x222227), RADIUS))
            .into();
        if tips && choices.len() == 1 {
            return w::tooltip(
                static_field,
                container(label("Apenas esta opção disponível neste computador.", 12, FADE))
                    .max_width(270)
                    .padding([7, 11])
                    .style(|_| panel(color!(0x18181c), color!(0x303038), 8.)),
                w::tooltip::Position::Bottom,
            )
            .gap(6)
            .padding(0)
            .snap_within_viewport(true)
            .delay(iced::time::Duration::from_millis(320))
            .into();
        }
        return static_field;
    }
    let trigger = container(
        row![medium(val, 14, WHITE).width(Fill), icon("down", 15., MUTED)]
            .align_y(Center)
            .spacing(8),
    )
    .width(Fill)
    .padding([9, 13])
    .style(|_| panel(FIELD, EDGE, RADIUS));

    let mut list = w::Column::new().spacing(2);
    for &opt in choices.iter() {
        let is_selected = opt == val;
        let item_content = row![
            medium(opt, 14, WHITE).width(Fill),
            if is_selected {
                El::from(icon("check", 14., BRIGHT))
            } else {
                El::from(space().width(0))
            }
        ]
        .align_y(Center)
        .spacing(6);
        let item_btn = button(item_content)
            .width(Fill)
            .padding([7, 10])
            .on_press(Msg::Set(field, opt))
            .style(move |theme: &Theme, st| {
                let primary = theme.palette().primary;
                let bg = if is_selected {
                    mix(FIELD, primary, 0.22)
                } else if matches!(st, button::Status::Hovered | button::Status::Pressed) {
                    color!(0x2a2a31)
                } else {
                    CLEAR
                };
                button::Style {
                    background: Some(bg.into()),
                    border: border(CLEAR, 6.),
                    text_color: WHITE,
                    ..Default::default()
                }
            });
        list = list.push(item_btn);
    }

    let menu = container(
        scrollable(container(list).padding(4).width(Fill))
            .direction(w::scrollable::Direction::Vertical(
                w::scrollable::Scrollbar::new().width(5).scroller_width(5),
            ))
            .style(|t, st| {
                let mut style = w::scrollable::default(t, st);
                style.vertical_rail.background = None;
                style.vertical_rail.scroller.background = color!(0x666670).into();
                style
            }),
    )
    .width(Fill)
    .style(|_| panel(FIELD, OUTLINE, RADIUS));

    crate::motion::dropdown_menu(trigger, menu, 230.0, animate, RADIUS)
}

fn scroller<'a>(inner: impl Into<El<'a>>) -> w::Scrollable<'a, Msg> {
    scrollable(inner)
        .id("conteudo")
        .direction(w::scrollable::Direction::Vertical(
            w::scrollable::Scrollbar::new().width(5).scroller_width(5),
        ))
        .style(|t, st| {
            let mut style = w::scrollable::default(t, st);
            style.vertical_rail.background = None;
            style.vertical_rail.scroller.background = color!(0x777777).into();
            style
        })
}
fn mark<'a>(listening: bool, playing: bool, animate: bool) -> El<'a> {
    row![
        crate::motion::brand_logo(listening, playing, animate),
        heading("CoreShift", 20, WHITE)
    ]
    .align_y(Center)
    .spacing(10)
    .into()
}
fn section<'a>(key: &str, name: &'a str) -> El<'a> {
    container(row![line(key, name), divider()].spacing(14).align_y(Center))
        .padding(iced::Padding {
            top: 4.,
            bottom: 2.,
            ..Default::default()
        })
        .into()
}
fn section_tip<'a>(key: &str, name: &'a str, tip: &'a str, show_tips: bool) -> El<'a> {
    let head: El<'a> = if show_tips {
        let trigger = row![icon(key, 15., MUTED), bold(name, 13, FADE), icon("info", 13., MUTED)]
            .align_y(Center)
            .spacing(7);
        let card = container(
            column![bold(name, 12, WHITE), label(tip, 12, FADE)].spacing(3),
        )
        .max_width(300)
        .padding([9, 12])
        .style(|_| panel(color!(0x18181c), color!(0x303038), 8.));
        w::tooltip(trigger, card, w::tooltip::Position::Bottom)
            .gap(6)
            .padding(0)
            .snap_within_viewport(true)
            .delay(iced::time::Duration::from_millis(300))
            .into()
    } else {
        line(key, name)
    };
    container(row![head, divider()].spacing(14).align_y(Center))
        .padding(iced::Padding {
            top: 4.,
            bottom: 2.,
            ..Default::default()
        })
        .into()
}
fn datum<'a>(
    name: &'a str,
    desc: impl text::IntoFragment<'a>,
    value: El<'a>,
    narrow: bool,
) -> El<'a> {
    let desc = desc.into_fragment();
    let mut title = column![medium(name, 14, WHITE)].width(Fill).spacing(3);
    if !desc.is_empty() {
        title = title.push(label(desc, 13, FADE))
    }
    if narrow {
        column![title, value].spacing(8).into()
    } else {
        row![title, value].spacing(18).align_y(Center).into()
    }
}
fn choice<'a>(
    title: &'a str,
    f: Field,
    val: Label,
    choices: impl Into<std::borrow::Cow<'a, [Label]>>,
    width: f32,
    animate: bool,
    tips: bool,
) -> El<'a> {
    let narrow = width < 470.;
    let control = container(select(val, choices.into(), f, animate, tips)).width(if narrow {
        iced::Length::Fill
    } else {
        iced::Length::Fixed((width * 0.38).clamp(220., 340.))
    });
    datum(title, "", control.into(), narrow)
}
fn page_title<'a>(name: &'a str, explain: impl text::IntoFragment<'a>) -> El<'a> {
    column![heading(name, 24, WHITE), label(explain, 13, FADE)]
        .spacing(4)
        .into()
}
fn help(msg: &Msg, live: bool) -> Option<Label> {
    Some(match msg {
        Msg::Play => "Inicia a simulação sem abrir o jogo.",
        Msg::TestDisplay => "Aplica a resolução por 10 segundos e restaura automaticamente.",
        Msg::Finish => "Fecha todas as instâncias simuladas e devolve o desktop.",
        Msg::Focus => "Alterna o foco mantendo a resolução ativa.",
        Msg::Another => "Simula uma segunda instância do mesmo jogo.",
        Msg::CloseOne => "Mantém a sessão até a última instância fechar.",
        Msg::Monitor(true) => {
            if live {
                "Observa os executáveis cadastrados em segundo plano."
            } else {
                "Permite iniciar partidas simuladas."
            }
        }
        Msg::Measure => {
            if live {
                "Envia 5 consultas UDP reais na porta 53 para cada servidor."
            } else {
                "Compara tempos de resposta simulados."
            }
        }
        Msg::Reset => "Descarta os dados simulados e mantém sua aparência.",
        Msg::RestoreSystem => {
            if live {
                "Restaura os backups gravados antes das alterações no Registro."
            } else {
                "Desfaz os ajustes simulados de sistema."
            }
        }
        Msg::UpgradeWinget(_) => "Atualiza em segundo plano via WinGet sem abrir console.",
        Msg::Pick(_) => "Volta ao perfil da partida em andamento.",
        _ => return None,
    })
}

#[derive(Default)]
pub struct Interface {
    pub demo: Demo,
    pub core: crate::engine::LiveEngine,
    path: Option<std::path::PathBuf>,
}
impl Interface {
    pub fn open(path: Option<std::path::PathBuf>) -> Self {
        let mut app = Self {
            path,
            ..Self::default()
        };
        match app.path.as_deref().map(crate::appearance::Appearance::load) {
            Some(Ok(value)) => app.demo.appearance = value,
            _ => app.demo.note = "Não foi possível ler as preferências locais.".into(),
        }
        app
    }

    pub fn open_live(path: Option<std::path::PathBuf>) -> Self {
        let mut app = Self::open(path);
        app.demo.profiles = crate::engine::profiles_path()
            .and_then(|p| crate::engine::load_profiles_from_disk(&p))
            .unwrap_or_default();
        app.demo.current = 0;
        if app.demo.profiles.is_empty() {
            app.demo.listening = false;
        }
        app.core = crate::engine::LiveEngine::open_live(&app.demo.profiles);
        app.core
            .update_desktop(app.demo.profiles.get(app.demo.current));
        app.demo.system = app.core.read_system_states();
        #[cfg(windows)]
        {
            app.demo.autostart = coreshift_windows::registry::read_autostart_enabled();
        }
        if let Some(desktop) = &app.core.live_desktop_label {
            app.demo.desktop[0] = desktop.clone();
        }
        if let Some(warning) = app.core.legacy_warning {
            app.demo.note = warning.into();
        }
        app
    }

    pub fn save_appearance(&mut self) {
        let saved = self
            .path
            .as_deref()
            .is_some_and(|path| self.demo.appearance.save(path).is_ok());
        self.demo.note = if saved {
            "Preferências salvas"
        } else {
            "Falha ao salvar. Ajustes válidos só nesta sessão."
        }
        .into();
    }

    fn feedback<'a>(&self, element: impl Into<El<'a>>, radius: f32, help: Option<Label>) -> El<'a> {
        let element = crate::motion::animate(element, self.demo.appearance.animate, radius);
        if let Some(message) = help {
            self.hint(element, message)
        } else {
            element
        }
    }

    fn swatches<'a>(&self, selected: Accent) -> El<'a> {
        let mut options = w::Row::new().spacing(8);
        for tint in Accent::ALL {
            let active = selected == tint;
            let color = tint.color();
            let mark = if active {
                icon("check", 17., INK).into()
            } else {
                El::from(space().width(17).height(17))
            };
            let dot = container(mark)
                .center_x(28)
                .center_y(28)
                .style(move |_| panel(color, CLEAR, 14.));
            let control =
                button(dot)
                    .padding(4)
                    .on_press(Msg::SetAccent(tint))
                    .style(move |_, state| button::Style {
                        border: border(
                            if active {
                                color
                            } else if state == button::Status::Hovered {
                                FADE
                            } else {
                                CLEAR
                            },
                            18.,
                        ),
                        ..Default::default()
                    });
            options = options.push(self.feedback(control, 18., Some(tint.name())));
        }
        options.into()
    }

    fn btn<'a>(
        &self,
        inner: impl Into<El<'a>>,
        msg: Msg,
        bg: Color,
        stroke: Color,
    ) -> button::Button<'a, Msg> {
        let animate = self.demo.appearance.animate;
        button(inner)
            .on_press(msg)
            .padding([9, 13])
            .style(move |theme: &Theme, st| {
                let primary = theme.palette().primary;
                let c = match (bg == BRIGHT, st) {
                    (true, button::Status::Hovered) if !animate => mix(primary, Color::WHITE, 0.22),
                    (true, button::Status::Pressed) => mix(primary, INK, 0.14),
                    (true, _) => primary,
                    (false, button::Status::Hovered) if !animate => color!(0x333333),
                    (false, button::Status::Pressed) => SELECTION,
                    _ => bg,
                };
                button::Style {
                    background: Some(c.into()),
                    border: border(stroke, if bg == BRIGHT { 11. } else { RADIUS }),
                    text_color: WHITE,
                    ..Default::default()
                }
            })
    }

    fn action<'a>(
        &self,
        name: impl text::IntoFragment<'a>,
        key: &str,
        msg: Msg,
        primary: bool,
    ) -> El<'a> {
        let fg = if primary { INK } else { WHITE };
        let tip = help(&msg, self.core.live_mode);
        let text_el = if primary {
            bold(name, 14, fg)
        } else {
            medium(name, 14, fg)
        };
        let control = self.btn(
            row![icon(key, 15., fg), text_el]
                .spacing(8)
                .align_y(Center),
            msg,
            if primary { BRIGHT } else { FIELD },
            if primary { CLEAR } else { EDGE },
        );
        self.feedback(control, if primary { 11. } else { RADIUS }, tip)
    }

    fn small<'a>(&self, name: &'a str, msg: Msg) -> El<'a> {
        let tip = help(&msg, self.core.live_mode);
        self.feedback(
            self.btn(medium(name, 13, WHITE), msg, FIELD, EDGE)
                .padding([8, 12]),
            RADIUS,
            tip,
        )
    }

    fn hint<'a>(&self, element: impl Into<El<'a>>, message: &'a str) -> El<'a> {
        if !self.demo.appearance.tips {
            return element.into();
        }
        w::tooltip(
            element,
            container(medium(message, 12, WHITE))
                .max_width(270)
                .padding([7, 11])
                .style(|_| panel(color!(0x18181c), color!(0x303038), 8.)),
            w::tooltip::Position::Bottom,
        )
        .gap(6)
        .padding(0)
        .snap_within_viewport(true)
        .delay(iced::time::Duration::from_millis(300))
        .into()
    }

    fn text_action<'a>(&self, key: &str, name: &'a str, msg: Msg) -> El<'a> {
        let tip = help(&msg, self.core.live_mode);
        let control = self
            .btn(
                row![icon(key, 15., FADE), medium(name, 13, FADE)]
                    .align_y(Center)
                    .spacing(6),
                msg,
                CLEAR,
                CLEAR,
            )
            .padding([6, 8]);
        self.feedback(control, RADIUS, tip)
    }

    pub fn theme(&self) -> Theme {
        use std::sync::OnceLock;
        static THEMES: [OnceLock<Theme>; Accent::ALL.len()] =
            [const { OnceLock::new() }; Accent::ALL.len()];
        let tint = self.demo.appearance.accent;
        THEMES[tint as usize]
            .get_or_init(|| {
                Theme::custom(
                    tint.name(),
                    iced::theme::Palette {
                        background: BG,
                        text: WHITE,
                        primary: tint.color(),
                        ..Theme::Dark.palette()
                    },
                )
            })
            .clone()
    }
    pub fn view(&self) -> El<'_> {
        let maximized = self.demo.maximized;
        crate::motion::window_resize_frame(
            w::responsive(move |size| self.layout(size.width, size.height)),
            !maximized,
        )
    }
    fn titlebar(&self, drawer: bool) -> El<'_> {
        let s = &self.demo;
        let drag_content: El<'_> = if drawer {
            container(
                row![
                    medium("CoreShift", 12, FADE),
                    gap(),
                ]
                .align_y(Center),
            )
            .padding([0, 14])
            .width(Fill)
            .height(36)
            .align_y(Center)
            .into()
        } else {
            container(space().width(Fill).height(36))
                .width(Fill)
                .height(36)
                .into()
        };
        let caption_btn = |glyph: &'static str, msg: Msg, close: bool| -> El<'_> {
            button(
                container(icon(glyph, 11.5, if close { BRIGHT } else { FADE }))
                    .width(46)
                    .height(36)
                    .center_x(46)
                    .center_y(36),
            )
            .padding(0)
            .on_press(msg)
            .style(move |_, st| {
                let bg = match (close, st) {
                    (true, button::Status::Pressed) => color!(0xa52216),
                    (true, button::Status::Hovered) => color!(0xc42b1c),
                    (false, button::Status::Pressed) => color!(0x2a2a31),
                    (false, button::Status::Hovered) => color!(0x212127),
                    _ => CLEAR,
                };
                button::Style {
                    background: Some(bg.into()),
                    border: border(CLEAR, 0.),
                    ..Default::default()
                }
            })
            .into()
        };
        let max_glyph = if s.maximized { "win-restore" } else { "win-max" };
        container(
            row![
                crate::motion::titlebar_drag(drag_content),
                caption_btn("win-min", Msg::WindowMinimize, false),
                caption_btn(max_glyph, Msg::WindowToggleMaximize, false),
                caption_btn("win-close", Msg::WindowCloseRequest, true),
            ]
            .align_y(Center),
        )
        .width(Fill)
        .height(36)
        .style(|_| panel(BG, CLEAR, 0.))
        .into()
    }
    fn nav(&self, drawer: bool, rail: bool, short: bool, wide: bool) -> El<'_> {
        let s = &self.demo;
        let top_pad = if short { 14 } else { 22 };
        let item_pad_v = if short { 8 } else { 10 };
        let logo: El<'_> = if rail {
            column![
                crate::motion::titlebar_drag(
                    container(crate::motion::brand_logo(
                        s.listening,
                        s.session.is_some(),
                        s.appearance.animate,
                    ))
                    .width(Fill)
                    .center_x(Fill)
                ),
                container(self.feedback(
                    self.btn(icon("arrow", 15., MUTED), Msg::ToggleSidebar, CLEAR, CLEAR)
                        .padding(5),
                    RADIUS,
                    Some("Expandir barra lateral"),
                ))
                .center_x(Fill)
            ]
            .spacing(6)
            .padding([top_pad, 0])
            .into()
        } else {
            let brand = crate::motion::titlebar_drag(
                row![
                    mark(s.listening, s.session.is_some(), s.appearance.animate),
                    gap()
                ]
                .width(Fill)
                .align_y(Center),
            );
            let mut header = row![brand].align_y(Center);
            if drawer {
                header = header.push(self.feedback(
                    self.btn(icon("x", 18., FADE), Msg::Menu, CLEAR, CLEAR)
                        .padding(6),
                    RADIUS,
                    Some("Fechar menu"),
                ));
            } else {
                header = header.push(self.feedback(
                    self.btn(icon("back", 15., MUTED), Msg::ToggleSidebar, CLEAR, CLEAR)
                        .padding(5),
                    RADIUS,
                    Some("Recolher barra lateral"),
                ));
            }
            container(header).padding([top_pad, 16]).into()
        };

        let mut links = w::Column::new().spacing(4);
        for (i, (key, title)) in PAGES.iter().enumerate() {
            let active = s.page == i;
            let color = if active {
                s.appearance.accent.color()
            } else {
                FADE
            };
            let nav_label = if i == 0 { "Perfis de jogos" } else { title };
            let btn: El<'_> = if rail {
                let item = button(container(icon(key, 19., color)).center_x(Fill))
                    .padding([item_pad_v, 0])
                    .width(Fill)
                    .on_press(Msg::Nav(i))
                    .style(move |_, st| button::Style {
                        background: Some(
                            if !active
                                && matches!(
                                    st,
                                    button::Status::Hovered | button::Status::Pressed
                                )
                            {
                                FIELD
                            } else {
                                CLEAR
                            }
                            .into(),
                        ),
                        border: border(CLEAR, RADIUS),
                        ..Default::default()
                    });
                container(self.feedback(item, RADIUS, Some(nav_label)))
                    .padding([0, 8])
                    .into()
            } else {
                let text_el = if active {
                    bold(nav_label, 14, color)
                } else {
                    medium(nav_label, 14, color)
                };
                let content = row![icon(key, 18., color), text_el]
                    .spacing(12)
                    .align_y(Center);
                let item = button(content)
                    .padding([item_pad_v, 12])
                    .width(Fill)
                    .on_press(Msg::Nav(i))
                    .style(move |_, st| button::Style {
                        background: Some(
                            if !active
                                && matches!(
                                    st,
                                    button::Status::Hovered | button::Status::Pressed
                                )
                            {
                                FIELD
                            } else {
                                CLEAR
                            }
                            .into(),
                        ),
                        border: border(CLEAR, RADIUS),
                        ..Default::default()
                    });
                container(self.feedback(item, RADIUS, None))
                    .padding([0, 8])
                    .into()
            };
            links = links.push(btn);
        }
        let links = crate::motion::nav_rail(links, s.page, s.appearance.animate);
        let live_active = self.core.coordinator.active_session().is_some();
        let status = if !s.listening {
            "Pausado"
        } else if s.session.is_some() || live_active {
            "Partida em andamento"
        } else {
            "Aguardando um jogo"
        };
        let pulse_color = if s.listening {
            s.appearance.accent.color()
        } else {
            MUTED
        };
        let lower: El<'_> = if rail {
            let toggle_box = column![
                divider(),
                container(switch(s.listening, Msg::Monitor, s.appearance.animate))
                    .center_x(Fill),
                container(self.hint(icon("pulse", 15., pulse_color), status)).center_x(Fill),
            ]
            .spacing(10);
            container(toggle_box)
                .padding([if short { 12 } else { 18 }, 10])
                .into()
        } else {
            let block = column![
                divider(),
                row![
                    medium("Monitoramento", 13, WHITE),
                    gap(),
                    switch(s.listening, Msg::Monitor, s.appearance.animate)
                ]
                .align_y(Center),
                row![icon("pulse", 14., pulse_color), label(status, 12, FADE)]
                    .spacing(7)
                    .align_y(Center)
            ]
            .spacing(if short { 7 } else { 10 });
            container(block)
                .padding([if short { 14 } else { 20 }, 20])
                .into()
        };
        let aside = column![
            logo,
            space().height(if short { 8 } else { 14 }),
            links,
            space().height(Fill),
            lower
        ]
        .height(Fill);
        let nav_width = if drawer {
            252
        } else if rail {
            68
        } else if wide {
            244
        } else {
            224
        };
        let nav = container(aside)
            .width(nav_width)
            .height(Fill)
            .style(|_| panel(PANEL, CLEAR, 0.));
        row![
            nav,
            container(space().width(1).height(Fill)).style(|_| panel(EDGE, CLEAR, 0.))
        ]
        .into()
    }
    fn layout(&self, width: f32, height: f32) -> El<'_> {
        let s = &self.demo;
        let drawer = width < 720.;
        let rail = !drawer && (s.sidebar_collapsed || width < 960.);
        let wide = width >= 1480.;
        let short = height < 600.;
        let side_w = if drawer {
            0.
        } else if rail {
            69.
        } else if wide {
            245.
        } else {
            225.
        };
        let cap = if wide { 1180. } else { 1040. };
        let max_w = (width - side_w).min(cap);
        let pad = if max_w < 520. {
            16
        } else if max_w < 760. {
            26
        } else if wide {
            48
        } else {
            38
        };
        let w = max_w - (pad * 2) as f32;
        let condensed = s.appearance.layout == "Compacto" || height < 705.;
        let page = if s.page != 0 {
            self.secondary(w)
        } else if let Some(f) = &s.form {
            self.form(f)
        } else if s.chooser || s.profiles.is_empty() {
            self.chooser(w)
        } else {
            self.profile(w, condensed || (s.active() && height < 805.))
        };
        let mut main = w::Column::new().width(Fill).push(self.titlebar(drawer));
        if drawer {
            main = main
                .push(
                    container(
                        row![
                            self.feedback(
                                self.btn(icon("menu", 21., WHITE), Msg::Menu, CLEAR, CLEAR)
                                    .padding(5),
                                RADIUS,
                                Some("Abrir menu")
                            ),
                            bold(PAGES[s.page].1, 17, WHITE),
                            gap(),
                            label(
                                if s.listening {
                                    "Monitorando"
                                } else {
                                    "Pausado"
                                },
                                13,
                                FADE
                            ),
                            switch(s.listening, Msg::Monitor, s.appearance.animate)
                        ]
                        .spacing(9)
                        .align_y(Center),
                    )
                    .padding([10, 14])
                    .width(Fill)
                    .style(|_| panel(PANEL, CLEAR, 0.)),
                )
                .push(divider())
        }
        if let Some(conflict) = self.core.coordinator.pending_conflict() {
            let msg = format!(
                "Conflito de recuperação em {}: modo atual {} (alvo salvo {}).",
                conflict.record.monitor, conflict.observed_mode, conflict.record.return_target
            );
            let bar = row![
                icon("info", 17., s.appearance.accent.color()),
                label(msg, 13, WHITE).width(Fill),
                self.small("Manter atual", Msg::ResolveConflict(false)),
                self.small("Restaurar salvo", Msg::ResolveConflict(true)),
            ]
            .spacing(8)
            .align_y(Center);
            main = main
                .push(container(bar).padding([9, pad]).width(Fill))
                .push(divider());
        }
        let page = container(
            container(page)
                .padding(iced::Padding {
                    top: if condensed { 6. } else { 10. },
                    right: pad as f32,
                    bottom: if condensed { 17. } else { 25. },
                    left: pad as f32,
                })
                .max_width(cap)
                .width(Fill),
        )
        .center_x(Fill);
        main = main.push(scroller(page).height(Fill));
        let live_session = self.core.coordinator.active_session();
        let mut feedback = if !s.note.is_empty() {
            Some(label(&s.note, 13, BRIGHT))
        } else if let Some(active) = live_session {
            Some(label(
                format!("{} em execução", active.profile.name),
                13,
                BRIGHT,
            ))
        } else {
            s.session
                .as_ref()
                .filter(|_| !s.active() || s.page != 0 || s.chooser || s.form.is_some())
                .map(|session| label(format!("{} em execução", session.profile.name), 13, BRIGHT))
        };
        let display_text = if self.core.live_mode {
            self.core
                .live_desktop_label
                .clone()
                .unwrap_or_else(|| s.display())
        } else {
            s.display()
        };
        let mut footer = row![
            icon("monitor", 15., MUTED),
            label(
                if s.session.is_some() || live_session.is_some() {
                    "Em uso"
                } else {
                    "Desktop"
                },
                12,
                MUTED
            ),
            bold(display_text, 12, WHITE),
            gap()
        ]
        .align_y(Center)
        .spacing(7);
        if max_w >= 645.
            && let Some(note) = feedback.take()
        {
            footer = footer
                .push(container(note).max_width(w - 337.))
                .push(space().width(9))
        }
        footer = if self.core.live_mode {
            footer
                .push(icon("pulse", 14., s.appearance.accent.color()))
                .push(medium("Windows", 12, FADE))
        } else {
            footer
                .push(icon("flask", 14., MUTED))
                .push(medium("Simulação", 12, FADE))
        };
        main = main.push(divider());
        if let Some(note) = feedback {
            main = main.push(container(note).padding([3, pad]))
        }
        main = main.push(container(footer).padding([11, pad]).width(Fill));
        let canvas = container(main)
            .width(Fill)
            .height(Fill)
            .style(|_| panel(BG, CLEAR, 0.));
        if !drawer {
            return row![self.nav(false, rail, short, wide), canvas].into();
        }
        stack![
            canvas,
            crate::motion::drawer(
                s.menu,
                self.nav(true, false, short, false),
                Msg::Menu,
                s.appearance.animate
            )
        ]
        .into()
    }
    fn chooser(&self, w: f32) -> El<'_> {
        let s = &self.demo;
        let mut body = column![
            row![
                heading("Escolher jogo", 22, WHITE),
                gap(),
                self.feedback(
                    self.btn(icon("x", 18., FADE), Msg::Cancel, CLEAR, CLEAR)
                        .padding(6),
                    RADIUS,
                    Some("Fechar busca (Esc)")
                )
            ]
            .align_y(Center)
        ]
        .spacing(16);
        if s.profiles.is_empty() {
            return column![
                page_title(
                    "Seus jogos",
                    if self.core.live_mode {
                        "Adicione o executável de um jogo para o CoreShift monitorar e aplicar seu perfil."
                    } else {
                        "Crie um perfil para simular uma partida."
                    }
                ),
                self.action("Novo perfil", "plus", Msg::Edit(true), true)
            ]
            .spacing(20)
            .into();
        }
        let query = s.search.trim().to_lowercase();
        let mut results = s
            .profiles
            .iter()
            .enumerate()
            .filter(|(_, p)| p.matches(&query))
            .peekable();
        let first = results.peek().map(|(i, _)| Msg::Pick(*i));
        let empty = first.is_none();
        body = body.push(
            field("Buscar por nome ou executável", &s.search, Msg::Search)
                .id("busca")
                .on_submit_maybe(first),
        );
        for (i, p) in results {
            let color = if i == s.current {
                s.appearance.accent.color()
            } else {
                BRIGHT
            };
            let mut item = row![
                icon("pad", 21., color),
                column![bold(&p.name, 16, color), label(&p.exe, 13, FADE)]
                    .spacing(4)
                    .width(Fill)
            ]
            .align_y(Center)
            .spacing(15);
            if s.session.as_ref().is_some_and(|a| a.index == i) {
                item = item.push(bold("Em jogo", 13, BRIGHT))
            } else if w > 510. && p.resolution {
                item = item.push(label(format!("{} · {}", p.mode, p.rate), 14, FADE))
            }
            item = item.push(icon(
                if i == s.current { "check" } else { "arrow" },
                17.,
                color,
            ));
            body = body.push(crate::motion::row_action(
                self.btn(
                    item,
                    Msg::Pick(i),
                    if i == s.current { FIELD } else { CLEAR },
                    CLEAR,
                )
                .padding([6, 8])
                .width(Fill),
                s.appearance.animate,
                RADIUS,
            ));
        }
        if empty {
            body = body
                .push(label("Nenhum perfil encontrado.", 15, FADE))
                .push(self.small("Limpar busca", Msg::Search(String::new())))
        }
        body.push(divider())
            .push(self.action("Novo perfil", "plus", Msg::Edit(true), false))
            .into()
    }
    fn profile(&self, w: f32, compact: bool) -> El<'_> {
        let s = &self.demo;
        let p = &s.profiles[s.current];
        let narrow = w < 610.;
        let long = p.name.chars().count() > 21;
        let stacked = narrow || (long && w < 780.);
        let title_width = if stacked { w } else { w - 330. };
        let title = row![
            container(heading(&p.name, if w < 430. { 21 } else { 24 }, WHITE))
                .max_width(title_width - 31.),
            icon("down", 17., s.appearance.accent.color())
        ]
        .spacing(8)
        .align_y(Center);
        let selector = self.feedback(
            self.btn(title, Msg::Choose, CLEAR, CLEAR).padding(0),
            RADIUS,
            Some("Escolher jogo"),
        );
        let exe_short = std::path::Path::new(&p.exe)
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(p.exe.as_str());
        let exe_label: El<'_> = if exe_short != p.exe {
            self.hint(label(exe_short, 13, FADE), &p.exe)
        } else {
            label(exe_short, 13, FADE).into()
        };
        let file = row![exe_label, self.text_action("edit", "Editar", Msg::Edit(false))]
            .align_y(Center)
            .spacing(8);
        let identity = column![selector, file].spacing(3);
        let play = if self.core.live_mode {
            if self.core.display_test.is_some() {
                self.action("Cancelar teste", "stop", Msg::TestDisplay, true)
            } else if !s.listening {
                self.action("Ativar monitoramento", "pulse", Msg::Monitor(true), true)
            } else if self.core.coordinator.active_session().is_some() {
                label("Em partida", 14, BRIGHT).into()
            } else {
                self.action("Testar 10 s", "monitor", Msg::TestDisplay, true)
            }
        } else if s.active() {
            self.action("Encerrar partida", "stop", Msg::Finish, true)
        } else if let Some(a) = &s.session {
            self.action("Ver partida", "pulse", Msg::Pick(a.index), true)
        } else if s.listening {
            self.action("Simular partida", "play", Msg::Play, true)
        } else {
            self.action("Ativar monitoramento", "pulse", Msg::Monitor(true), true)
        };
        let actions = row![
            self.text_action(
                "plus",
                if w < 460. { "Novo" } else { "Novo perfil" },
                Msg::Edit(true)
            ),
            play
        ]
        .align_y(Center)
        .spacing(10);
        let header: El = if stacked {
            column![identity, actions].spacing(13).into()
        } else {
            row![identity, gap(), actions].align_y(Center).into()
        };
        let mut body = column![header]
            .width(Fill)
            .spacing(if compact { 17 } else { 25 });
        if let Some(session) = s.session.as_ref().filter(|_| s.active()) {
            let summary = bold(
                format!(
                    "{}  ·  {} {}",
                    if session.focused {
                        "No jogo"
                    } else {
                        "Em segundo plano"
                    },
                    session.count,
                    if session.count == 1 {
                        "instância"
                    } else {
                        "instâncias"
                    }
                ),
                15,
                BRIGHT,
            );
            let mut buttons = row![self.small(
                if session.focused {
                    "Alt+Tab"
                } else {
                    "Voltar ao jogo"
                },
                Msg::Focus
            )]
            .spacing(8);
            buttons = buttons.push(if session.count < 2 {
                self.small("+ Instância", Msg::Another)
            } else {
                self.small("Fechar 1 instância", Msg::CloseOne)
            });
            let status: El = if narrow {
                column![summary, buttons].spacing(10).into()
            } else {
                row![summary, gap(), buttons].align_y(Center).into()
            };
            body = body.push(
                column![
                    status,
                    label("As edições valem para a próxima partida.", 13, FADE)
                ]
                .spacing(6),
            )
        }
        let tips = s.appearance.tips;
        let spacing = if compact { 7 } else { 12 };
        let mut display = column![
            section_tip(
                "monitor",
                "Vídeo",
                "Aplica a resolução ao abrir o jogo e devolve o desktop ao fechar. Salva recuperação em disco antes de alterar o vídeo.",
                tips,
            ),
            datum(
                "Aplicar resolução ao abrir o jogo",
                "O Alt+Tab mantém a resolução do jogo.",
                switch(p.resolution, Msg::Switch, s.appearance.animate),
                false
            )
        ]
        .spacing(spacing);
        let setting = |name: Label, f: Field, value: Label, default: &'static [Label]| {
            let (selected, options) = if self.core.live_mode && f != Field::Scaling {
                (
                    self.core.hardware.selected(f, value),
                    std::borrow::Cow::Owned(self.core.hardware.choices(p, f)),
                )
            } else {
                (value, std::borrow::Cow::Borrowed(default))
            };
            choice(name, f, selected, options, w, s.appearance.animate, tips)
        };
        if p.resolution {
            for (name, f, val, choices) in [
                ("Monitor", Field::Monitor, p.screen, MONITORS),
                ("Resolução", Field::Mode, p.mode, MODES),
                ("Taxa de atualização", Field::Rate, p.rate, RATES),
                ("Escala de tela", Field::Scaling, p.scaling, SCALINGS),
                ("Ao fechar o jogo", Field::Return, p.back, RETURNS),
            ] {
                display = display.push(setting(name, f, val, choices));
            }
            display = display.push(datum(
                "Evitar troca de tela no Alt+Tab",
                "Sincroniza o padrão do Windows durante a partida e restaura ao fechar.",
                switch(p.persist_alt_tab, Msg::PersistAltTab, s.appearance.animate),
                false,
            ));
            if self.core.live_mode && self.core.hardware.monitor_id(p.screen).is_none() {
                display = display.push(label(
                    "Reconecte o monitor ou escolha outro. Os ajustes salvos foram mantidos.",
                    13,
                    FADE,
                ));
            }
        }
        let perf = column![
            section_tip(
                "cpu",
                "Desempenho",
                "Ajusta prioridade de CPU e GPU apenas no processo do jogo e ativa o plano de energia escolhido durante a partida.",
                tips,
            ),
            choice(
                "Prioridade da CPU",
                Field::Cpu,
                p.cpu,
                PRIORITIES,
                w,
                s.appearance.animate,
                tips
            ),
            choice(
                "Prioridade da GPU",
                Field::Gpu,
                p.gpu,
                PRIORITIES,
                w,
                s.appearance.animate,
                tips
            ),
            setting("Plano de energia", Field::Energy, p.energy, ENERGY)
        ]
        .spacing(spacing);
        let keys = column![
            section_tip(
                "keyboard",
                "Teclado",
                "Bloqueia a tecla Windows durante a partida usando hook padrão do sistema, sem injetar nada no jogo.",
                tips,
            ),
            datum(
                "Bloquear a tecla Windows",
                "O bloqueio continua ao alternar entre janelas.",
                switch(p.block, Msg::Key, s.appearance.animate),
                false
            )
        ]
        .spacing(spacing);
        body.push(display).push(perf).push(keys).into()
    }

    fn form<'a>(&'a self, f: &'a Form) -> El<'a> {
        let mut body = column![
            self.text_action(
                "back",
                if f.confirm {
                    "Voltar à edição"
                } else {
                    "Voltar aos perfis"
                },
                Msg::Cancel
            ),
            heading(
                if f.confirm {
                    "Remover perfil?"
                } else if f.new {
                    "Novo perfil"
                } else {
                    "Editar perfil"
                },
                24,
                WHITE
            )
        ]
        .spacing(19);
        if f.confirm {
            let s = &self.demo;
            let message = if s.active() {
                "Isso também encerra a partida simulada."
            } else {
                "Só o perfil desta simulação será removido."
            };
            body = body
                .push(bold(&s.profiles[s.current].name, 17, WHITE))
                .push(label(message, 15, FADE))
                .push(
                    row![
                        self.small("Cancelar", Msg::Cancel),
                        gap(),
                        self.action("Remover perfil", "trash", Msg::ConfirmRemove, false)
                    ]
                    .align_y(Center),
                );
        } else {
            let error = || {
                row![icon("info", 17., WHITE), bold(f.error, 14, WHITE)]
                    .spacing(8)
                    .align_y(Center)
            };
            let name_error = f.name_invalid();
            let mut name = column![
                label("Nome do jogo", 15, WHITE),
                field("Meu jogo", &f.name, Msg::Name)
                    .id("nome")
                    .on_submit(Msg::Tab(false))
            ]
            .spacing(7);
            let exe_row: El = if self.core.live_mode {
                row![
                    field(r"C:\Jogos\jogo.exe", &f.exe, Msg::Exe)
                        .id("exe")
                        .on_submit(Msg::Save),
                    self.small("Procurar .exe", Msg::PickExeFile)
                ]
                .spacing(8)
                .align_y(Center)
                .into()
            } else {
                field("jogo.exe", &f.exe, Msg::Exe)
                    .id("exe")
                    .on_submit(Msg::Save)
                    .into()
            };
            let mut exe = column![
                label(
                    if self.core.live_mode {
                        "Caminho do executável"
                    } else {
                        "Executável simulado"
                    },
                    15,
                    WHITE
                ),
                exe_row
            ]
            .spacing(7);
            if !f.error.is_empty() {
                if name_error {
                    name = name.push(error());
                } else {
                    exe = exe.push(error());
                }
            }
            exe = exe.push(label(
                if self.core.live_mode {
                    "O perfil é aplicado automaticamente quando este executável abrir."
                } else {
                    "Nenhum programa será aberto."
                },
                14,
                FADE,
            ));
            body = body.push(name).push(exe);
            let mut actions = w::Row::new().align_y(Center);
            if !f.new {
                actions = actions.push(self.text_action("trash", "Remover", Msg::Remove))
            }
            body = body
                .push(divider())
                .push(actions.push(gap()).push(self.action(
                    "Salvar perfil",
                    "check",
                    Msg::Save,
                    true,
                )))
        }
        container(body).width(Fill).max_width(610).into()
    }
    fn secondary(&self, w: f32) -> El<'_> {
        let s = &self.demo;
        let mut body = w::Column::new()
            .width(Fill)
            .spacing(if s.appearance.layout == "Compacto" {
                15
            } else {
                23
            });
        match s.page {
            1 => {
                let compact = s.appearance.layout == "Compacto";
                let row_gap = if compact { 10 } else { 14 };
                body = body.push(page_title(
                    "Sistema",
                    if self.core.live_mode {
                        "Ajustes do Windows aplicados na sua conta, com leitura ao vivo e restauração segura."
                    } else {
                        "Experimente os ajustes de sistema sem modificar o Windows."
                    },
                ));
                let mut tabs = w::Row::new().spacing(3);
                for (t_idx, &tab_name) in SYSTEM_TABS.iter().enumerate() {
                    let active = s.system_tab == t_idx;
                    let pill = button(if active {
                        bold(tab_name, 13, INK)
                    } else {
                        medium(tab_name, 13, FADE)
                    })
                    .padding([6, 13])
                    .on_press(Msg::SystemTab(t_idx))
                    .style(move |theme: &Theme, st| {
                        let primary = theme.palette().primary;
                        let bg = if active {
                            primary
                        } else if matches!(st, button::Status::Hovered | button::Status::Pressed) {
                            color!(0x24242a)
                        } else {
                            CLEAR
                        };
                        button::Style {
                            background: Some(bg.into()),
                            border: border(CLEAR, 7.),
                            text_color: if active { INK } else { WHITE },
                            ..Default::default()
                        }
                    });
                    tabs = tabs.push(self.feedback(pill, 7., None));
                }
                let tab_bar = container(tabs)
                    .padding(3)
                    .style(|_| panel(color!(0x161619), color!(0x26262c), 10.));
                body = body.push(tab_bar);

                let (sec_icon, sec_name, sec_tip) = match s.system_tab {
                    0 => (
                        "pad",
                        "Jogos",
                        "Ajustes nativos do Windows lidos ao vivo no Registro. O estado original é salvo em backup antes da primeira alteração.",
                    ),
                    1 => (
                        "grid",
                        "Interface",
                        "Controla efeitos visuais, transparência e animações do próprio Windows com restauração segura pelos backups salvos.",
                    ),
                    2 => (
                        "bolt",
                        "Sugestões do Windows",
                        "Controla recomendações, dicas, anúncios e lembretes do Windows para esta conta.",
                    ),
                    _ => (
                        "settings",
                        "Privacidade",
                        "Preferências de privacidade da conta atual (Menu Iniciar, digitação e voz online) com backup automático.",
                    ),
                };

                #[cfg(windows)]
                let dvr = self.core.dvr_status;

                let mut primary_group =
                    column![section_tip(sec_icon, sec_name, sec_tip, s.appearance.tips)]
                        .spacing(row_gap);

                for (i, &(tab_idx, title, base_desc)) in SYSTEM_ITEMS.iter().enumerate() {
                    if tab_idx != s.system_tab {
                        continue;
                    }
                    let mut effective_desc: std::borrow::Cow<'_, str> =
                        std::borrow::Cow::Borrowed(base_desc);
                    #[cfg(windows)]
                    if self.core.live_mode {
                        if i == 0 && dvr.game_mode_policy_blocked {
                            effective_desc = std::borrow::Cow::Borrowed(
                                "Bloqueado por política de máquina (AllowAutoGameMode = 0).",
                            );
                        } else if i == 2
                            && (dvr.policy_blocked || dvr.service_disabled == Some(true))
                        {
                            effective_desc = std::borrow::Cow::Borrowed(
                                "Bloqueado no computador (política/serviço DVR desativado).",
                            );
                        }
                    }

                    let (row_desc, control): (std::borrow::Cow<'_, str>, El<'_>) =
                        match s.system[i] {
                            Some(value) => (
                                effective_desc,
                                switch(value, move |v| Msg::Option(i, v), s.appearance.animate),
                            ),
                            None => {
                                let pair = container(
                                    row![
                                        self.feedback(
                                            button(medium("Desligar", 12, FADE))
                                                .padding([5, 11])
                                                .on_press(Msg::Option(i, false))
                                                .style(|_, st| {
                                                    let bg = match st {
                                                        button::Status::Hovered
                                                        | button::Status::Pressed => FIELD,
                                                        _ => CLEAR,
                                                    };
                                                    button::Style {
                                                        background: Some(bg.into()),
                                                        border: border(CLEAR, 6.),
                                                        ..Default::default()
                                                    }
                                                }),
                                            6.,
                                            None,
                                        ),
                                        self.feedback(
                                            button(medium("Ligar", 12, WHITE))
                                                .padding([5, 11])
                                                .on_press(Msg::Option(i, true))
                                                .style(|_, st| {
                                                    let bg = match st {
                                                        button::Status::Hovered
                                                        | button::Status::Pressed => FIELD,
                                                        _ => CLEAR,
                                                    };
                                                    button::Style {
                                                        background: Some(bg.into()),
                                                        border: border(CLEAR, 6.),
                                                        ..Default::default()
                                                    }
                                                }),
                                            6.,
                                            None,
                                        ),
                                    ]
                                    .spacing(2)
                                    .align_y(Center),
                                )
                                .padding(3)
                                .style(|_| panel(PANEL, EDGE, RADIUS));
                                (
                                    std::borrow::Cow::Borrowed(
                                        "Padrão do Windows (estado não definido).",
                                    ),
                                    pair.into(),
                                )
                            }
                        };
                    primary_group = primary_group.push(datum(title, row_desc, control, false));
                }
                body = body.push(primary_group);

                if s.system_tab == 0 {
                    let mut dvr_group = column![section_tip(
                        "monitor",
                        "Game Bar e DVR",
                        "No Windows 11, o atalho Win+G abre o pacote Microsoft.XboxGamingOverlay mesmo com o serviço DVR desativado. Você pode bloquear apenas o Win+G ou remover o Game Bar desta conta (atenção: CPUs Ryzen X3D dual-CCD usam o Game Bar para estacionar núcleos).",
                        s.appearance.tips,
                    )]
                    .spacing(row_gap);

                    #[cfg(windows)]
                    let (gb_installed, svc_text, svc_is_disabled, win_g_blocked) =
                        if self.core.live_mode {
                            let svc = match (dvr.service_disabled, dvr.policy_blocked) {
                                (Some(true), _) => (
                                    "Desativado no computador (pede confirmação de administrador).",
                                    true,
                                ),
                                (_, true) => (
                                    "Bloqueado por política do sistema (pede confirmação de administrador).",
                                    true,
                                ),
                                (Some(false), false) => (
                                    "Ativo no computador (pede confirmação de administrador).",
                                    false,
                                ),
                                (None, false) => ("Estado do serviço não verificado.", false),
                            };
                            (
                                dvr.game_bar_installed,
                                svc.0,
                                svc.1,
                                dvr.win_g_hotkey_disabled,
                            )
                        } else {
                            (Some(false), "Desativado no computador (exige UAC para reativar).", true, false)
                        };
                    #[cfg(not(windows))]
                    let (gb_installed, svc_text, svc_is_disabled, win_g_blocked) = (
                        Some(false),
                        "Desativado no computador (exige UAC para reativar).",
                        true,
                        false,
                    );

                    fn ok_badge(text: &'static str) -> El<'static> {
                        container(
                            row![
                                icon("check", 12., color!(0x4ade80)),
                                bold(text, 11, color!(0x4ade80))
                            ]
                            .spacing(5)
                            .align_y(Center),
                        )
                        .center_x(114)
                        .padding([4, 8])
                        .style(|_| panel(color!(0x12261c), color!(0x1f4432), 7.))
                        .into()
                    }

                    fn badged_row<'a>(
                        title: &'static str,
                        badge: Option<&'static str>,
                        desc: &'static str,
                        control: El<'a>,
                    ) -> El<'a> {
                        let left = column![medium(title, 14, WHITE), label(desc, 13, FADE)]
                            .width(Fill)
                            .spacing(3);
                        let right: El<'a> = if let Some(b) = badge {
                            row![ok_badge(b), control]
                                .spacing(12)
                                .align_y(Center)
                                .into()
                        } else {
                            control
                        };
                        row![left, right].spacing(18).align_y(Center).into()
                    }

                    let (gb_badge, gb_desc, gb_control): (Option<&str>, &str, El<'_>) =
                        match gb_installed {
                            Some(true) => (
                                None,
                                "Desligar remove o Game Bar desta conta e desativa Win+G (aviso: Ryzen X3D).",
                                switch(
                                    true,
                                    |enable| {
                                        if enable {
                                            Msg::OpenGameBarStore
                                        } else {
                                            Msg::RemoveGameBar
                                        }
                                    },
                                    s.appearance.animate,
                                ),
                            ),
                            Some(false) => (
                                Some("Desinstalado"),
                                "Removido desta conta. Win+G desativado. Ligar abre a Store para reinstalar.",
                                switch(
                                    false,
                                    |enable| {
                                        if enable {
                                            Msg::OpenGameBarStore
                                        } else {
                                            Msg::RemoveGameBar
                                        }
                                    },
                                    s.appearance.animate,
                                ),
                            ),
                            None => (
                                None,
                                "Estado do pacote não verificado.",
                                medium("Não verificado", 13, FADE).into(),
                            ),
                        };
                    dvr_group = dvr_group.push(badged_row(
                        "Game Bar (esta conta)",
                        gb_badge,
                        gb_desc,
                        gb_control,
                    ));

                    if gb_installed != Some(false) {
                        dvr_group = dvr_group.push(datum(
                            "Bloquear atalho Win+G",
                            "Desativa Win+G no Explorer sem remover o Game Bar (vale ao reiniciar a sessão).",
                            switch(win_g_blocked, Msg::SetWinGDisabled, s.appearance.animate),
                            false,
                        ));
                    }

                    dvr_group = dvr_group.push(badged_row(
                        "Serviço DVR (computador)",
                        if svc_is_disabled {
                            Some("Desativado")
                        } else {
                            None
                        },
                        svc_text,
                        switch(
                            !svc_is_disabled,
                            |enable| Msg::SetDvrService(!enable),
                            s.appearance.animate,
                        ),
                    ));

                    body = body.push(dvr_group);
                }

                let restore_bar = row![
                    label(
                        "Os ajustes alterados aqui salvam backup automático antes da primeira escrita.",
                        12,
                        MUTED
                    )
                    .width(Fill),
                    self.action("Restaurar padrões", "refresh", Msg::RestoreSystem, false)
                ]
                .spacing(16)
                .align_y(Center);
                body = body.push(divider()).push(restore_bar);
            }
            2 => {
                let adapter_title = if self.core.live_mode {
                    self.core.adapter_name.as_str()
                } else {
                    "Ethernet"
                };
                let current_dns = if self.core.live_mode {
                    self.core.current_dns.as_str()
                } else {
                    s.dns
                };
                body = body
                    .push(page_title(
                        "Redes",
                        if self.core.live_mode {
                            "Meça servidores DNS via UDP real e configure o adaptador ativo."
                        } else {
                            "Compare servidores e simule uma mudança de DNS."
                        },
                    ))
                    .push(section_tip(
                        "globe",
                        "Conexão",
                        "Altera o DNS apenas no adaptador ativo (IPv4) e permite voltar ao DNS automático a qualquer momento.",
                        s.appearance.tips,
                    ))
                    .push(datum(
                        adapter_title,
                        "IPv4",
                        bold("Conectado", 14, BRIGHT).into(),
                        false,
                    ))
                    .push(choice(
                        "Provedor DNS",
                        Field::Dns,
                        s.draft,
                        DNS,
                        w,
                        s.appearance.animate,
                        s.appearance.tips,
                    ))
                    .push(datum(
                        "DNS atual",
                        current_dns,
                        row![
                            self.small("Restaurar", Msg::RestoreDns),
                            self.action("Aplicar", "check", Msg::ApplyDns, true)
                        ]
                        .spacing(8)
                        .align_y(Center)
                        .into(),
                        w < 460.,
                    ))
                    .push(section_tip(
                        "pulse",
                        "Tempo de resposta",
                        "Envia 5 consultas UDP reais na porta 53 para cada servidor e exibe a mediana em milissegundos.",
                        s.appearance.tips,
                    ))
                    .push(label(
                        if self.core.live_mode {
                            "Mediana de cinco consultas UDP reais na porta 53 por servidor."
                        } else {
                            "Mediana de cinco consultas simuladas por servidor."
                        },
                        14,
                        FADE,
                    ));
                if self.core.live_mode {
                    for sample in &self.core.dns_results {
                        let metric = match sample.median_ms() {
                            Some(ms) => format!("{ms} ms ({}/5)", sample.latencies_ms.len()),
                            None => "Sem resposta".into(),
                        };
                        let target_dns = DNS
                            .iter()
                            .copied()
                            .find(|&d| d == sample.server)
                            .unwrap_or(DNS[0]);
                        body = body.push(
                            row![
                                bold(&sample.server, 15, WHITE),
                                gap(),
                                bold(metric, 15, BRIGHT),
                                self.small(
                                    if s.draft == target_dns {
                                        "Selecionado"
                                    } else {
                                        "Selecionar"
                                    },
                                    Msg::Set(Field::Dns, target_dns)
                                )
                            ]
                            .align_y(Center)
                            .spacing(10),
                        );
                    }
                    body = body.push(self.action(
                        if self.core.dns_measuring {
                            "Medindo..."
                        } else if !self.core.dns_results.is_empty() {
                            "Medir novamente"
                        } else {
                            "Medir tempos"
                        },
                        "pulse",
                        Msg::Measure,
                        false,
                    ));
                } else {
                    if s.tested {
                        for (i, r) in [(1, "12 ms"), (2, "19 ms"), (3, "23 ms")] {
                            body = body.push(
                                row![
                                    bold(DNS[i], 15, WHITE),
                                    gap(),
                                    bold(r, 15, BRIGHT),
                                    self.small(
                                        if s.draft == DNS[i] {
                                            "Selecionado"
                                        } else {
                                            "Selecionar"
                                        },
                                        Msg::Set(Field::Dns, DNS[i])
                                    )
                                ]
                                .align_y(Center)
                                .spacing(10),
                            )
                        }
                    }
                    body = body.push(self.action(
                        if s.tested {
                            "Medir novamente"
                        } else {
                            "Simular medição"
                        },
                        "pulse",
                        Msg::Measure,
                        false,
                    ));
                }
            }
            3 => {
                if self.core.live_mode {
                    let refresh_btn = self.action(
                        if self.core.winget_busy {
                            "Consultando..."
                        } else {
                            "Buscar atualizações"
                        },
                        "refresh",
                        Msg::RefreshWinget,
                        true,
                    );
                    let header = row![
                        page_title("Atualizações", &self.core.winget_status),
                        gap(),
                        refresh_btn
                    ]
                    .align_y(Center)
                    .spacing(16);
                    body = body
                        .push(header)
                        .push(section_tip(
                            "download",
                            "Programas instalados (WinGet)",
                            "Consulta pacotes locais via WinGet e atualiza em segundo plano sem abrir janelas de console.",
                            s.appearance.tips,
                        ));
                    let mut pkg_list = w::Column::new().spacing(12);
                    for pkg in &self.core.winget_packages {
                        let desc = format!(
                            "{}  ·  {} → {}",
                            pkg.id, pkg.installed_version, pkg.available_version
                        );
                        pkg_list = pkg_list.push(datum(
                            &pkg.name,
                            desc,
                            self.small("Atualizar", Msg::UpgradeWinget(pkg.id.clone())),
                            false,
                        ));
                    }
                    body = body.push(pkg_list);
                } else {
                    let count = s.updates.iter().filter(|x| !**x).count();
                    let info = match count {
                        0 => "Todos os programas estão atualizados.".into(),
                        1 => "Uma atualização simulada disponível.".into(),
                        _ => format!("{count} atualizações simuladas disponíveis."),
                    };
                    body = body
                        .push(page_title("Atualizações", info))
                        .push(section("download", "Programas instalados"));
                    for (i, app) in APPS.iter().enumerate() {
                        let control = if s.updates[i] {
                            bold("Atualizado", 14, BRIGHT).into()
                        } else {
                            self.small("Atualizar", Msg::Update(i))
                        };
                        body = body.push(datum(app, "", control, false))
                    }
                    if count > 0 {
                        body = body.push(divider()).push(self.action(
                            "Atualizar todos",
                            "refresh",
                            Msg::Update(4),
                            true,
                        ))
                    }
                }
            }
            _ => {
                body=body.push(page_title("Preferências","As opções de aparência são salvas neste computador."))
                    .push(section("settings","Aparência"))
                    .push(datum("Cor de destaque",s.appearance.accent.name(),self.swatches(s.appearance.accent),w<326.))
                    .push(choice("Densidade dos ajustes",Field::Layout,s.appearance.layout,LAYOUTS,w,s.appearance.animate,s.appearance.tips))
                    .push(datum("Animações de botões e listas","Suaviza clique, realce, interruptores e abertura das listas.",switch(s.appearance.animate,Msg::Animations,s.appearance.animate),false))
                    .push(datum("Dicas ao passar o mouse","Explica categorias técnicas e ações sensíveis.",switch(s.appearance.tips,Msg::Tooltips,s.appearance.animate),false))
                    .push(section_tip("pulse","Sessão","Controla o monitoramento em segundo plano, inicialização com o Windows e o comportamento na bandeja.",s.appearance.tips))
                    .push(datum("Monitoramento","Pausar encerra a partida e devolve o desktop.",switch(s.listening,Msg::Monitor,s.appearance.animate),false))
                    .push(datum("Iniciar com o Windows","Abre automaticamente na bandeja ao iniciar a sessão do Windows.",switch(s.autostart,Msg::Autostart,s.appearance.animate),false))
                    .push(datum("Manter na bandeja ao fechar","Oculta a janela ao clicar em fechar e segue acessível pelo ícone do relógio.",switch(s.appearance.tray_on_close,Msg::TrayOnClose,s.appearance.animate),false));
                if self.core.live_mode {
                    let (warns, errs) = coreshift_core::logging::global().counts();
                    let w_lbl = if warns == 1 { "aviso" } else { "avisos" };
                    let e_lbl = if errs == 1 { "erro" } else { "erros" };
                    let summary = format!(
                        "Salvo em %LOCALAPPDATA%\\CoreShift\\logs\\coreshift.log ({warns} {w_lbl}, {errs} {e_lbl})."
                    );
                    body = body.push(section("info", "Diagnóstico e logs")).push(datum(
                        "Logs de execução",
                        summary,
                        self.action("Abrir pasta de logs", "folder", Msg::OpenLogsFolder, false),
                        w < 540.,
                    ));
                } else {
                    body = body
                        .push(section("flask","Simulação"))
                        .push(label("Reiniciar descarta os perfis e ajustes simulados. Sua aparência é mantida.",15,FADE))
                        .push(self.action("Reiniciar simulação","refresh",Msg::Reset,false));
                }
            }
        }
        body.into()
    }
}
