//! Exporta apenas a superfície do protótipo para revisão local. Não captura o desktop.
use crate::{
    model::{Accent, Msg},
    ui::{FONT, Interface},
};
use iced::{Size, Task, window};
use std::{fs::File, io::BufWriter, time::Duration};
pub fn run() -> iced::Result {
    let args: Vec<_> = std::env::args().collect();
    let width = args[2].parse::<f32>().unwrap();
    let height = args[3].parse::<f32>().unwrap();
    let scenario = args[4].clone();
    let start = move || {
        let mut app = Interface::default();
        let s = &mut app.demo;
        match scenario.as_str() {
            #[cfg(windows)]
            "hardware" => {
                // Só enumera o hardware. O exportador não ativa o motor de sessões.
                app.core.hardware = crate::hardware::Hardware::discover();
                app.core.live_mode = true;
                app.core.hardware.adjust(&mut s.profiles[0], true);
                app.core.update_desktop(s.profiles.first());
            }
            "list" => s.change(Msg::Choose),
            "missing" => {
                s.change(Msg::Choose);
                s.change(Msg::Search("Jogo de teste".into()));
            }
            "playing" => {
                s.change(Msg::Play);
                s.change(Msg::Another);
                s.change(Msg::Focus)
            }
            "edit" => s.change(Msg::Edit(true)),
            "error" => {
                s.change(Msg::Edit(true));
                s.change(Msg::Name("Meu perfil".into()));
                s.change(Msg::Exe("cs2.exe".into()));
                s.change(Msg::Save);
            }
            "paused" => s.change(Msg::Monitor(false)),
            "compact" => s.appearance.layout = "Compacto",
            "focus" => s.change(Msg::Pick(1)),
            "desktop" => {}
            "tooltip" => {}
            "no-tips" => s.change(Msg::Tooltips(false)),
            "no-effects" => {
                s.change(Msg::Nav(4));
                s.change(Msg::Animations(false));
                s.change(Msg::Tooltips(false));
            }
            "gray" => s.change(Msg::SetAccent(Accent::Gray)),
            "blue" => s.change(Msg::SetAccent(Accent::Blue)),
            "violet" => s.change(Msg::SetAccent(Accent::Violet)),
            "empty" => {
                s.profiles.clear();
                s.listening = false
            }
            "long" => {
                s.profiles[0].name = "Um nome longo para o jogo".into();
                s.profiles[0].exe = "jogo-de-teste-Win64-Shipping.exe".into()
            }
            "menu" => s.menu = true,
            index => s.change(Msg::Nav(index.parse().unwrap())),
        }
        let (_, open) = window::open(window::Settings {
            size: Size::new(width, height),
            visible: false,
            ..Default::default()
        });
        (
            app,
            open.then(|id| window::raw_id::<Msg>(id).map(move |hwnd| Msg::Paint(id, hwnd))),
        )
    };
    fn view(s: &Interface, _: window::Id) -> crate::ui::El<'_> {
        if hover_case() {
            crate::ui::El::new(TestPointer(s.view()))
        } else {
            s.view()
        }
    }
    iced::daemon(start, update, view)
        .executor::<crate::UiExecutor>()
        .font(crate::ui::FONTS[0])
        .font(crate::ui::FONTS[1])
        .font(crate::ui::FONTS[2])
        .font(crate::ui::FONTS[3])
        .default_font(FONT)
        .theme(|app: &Interface, _| app.theme())
        .run()
}
fn update(_ui: &mut Interface, msg: Msg) -> Task<Msg> {
    match msg {
        Msg::Paint(id, hwnd) => {
            repaint(hwnd);
            // O ensaio de repouso mede o processo antes da cópia de pixels e da codificação.
            let delay = if std::env::args().nth(6).as_deref() == Some("--idle") {
                4800
            } else if hover_case() {
                850
            } else {
                460
            };
            Task::perform(
                async move {
                    if hover_case() {
                        std::thread::sleep(Duration::from_millis(600));
                        repaint(hwnd);
                        std::thread::sleep(Duration::from_millis(delay - 600));
                    } else {
                        std::thread::sleep(Duration::from_millis(delay));
                    }
                },
                move |_| Msg::Capture(id),
            )
        }
        Msg::Capture(id) => window::screenshot(id).map(|img| {
            let mut encoder = png::Encoder::new(
                BufWriter::new(File::create(std::env::args().nth(5).unwrap()).unwrap()),
                img.size.width,
                img.size.height,
            );
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&img.rgba).unwrap();
            writer.finish().unwrap();
            std::process::exit(0)
        }),
        _ => Task::none(),
    }
}

fn repaint(hwnd: u64) {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn PostMessageW(hwnd: isize, msg: u32, w: usize, l: isize) -> i32;
        }
        // SAFETY: WM_PAINT para a janela deste ensaio, sem dados externos.
        assert_ne!(unsafe { PostMessageW(hwnd as isize, 15, 0, 0) }, 0);
    }
}

fn hover_case() -> bool {
    matches!(
        std::env::args().nth(4).as_deref(),
        Some("tooltip" | "no-tips")
    )
}

// Cursor virtual em Simular partida (1120 × 760). Não movimenta o mouse real.
use iced::{
    Event, Length, Rectangle, Renderer, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer,
        widget::{Tree, tree},
    },
};
struct TestPointer<'a>(crate::ui::El<'a>);
const POINTER: mouse::Cursor = mouse::Cursor::Available(iced::Point { x: 1005., y: 58. });

impl Widget<Msg, Theme, Renderer> for TestPointer<'_> {
    fn size(&self) -> Size<Length> {
        self.0.as_widget().size()
    }
    fn tag(&self) -> tree::Tag {
        self.0.as_widget().tag()
    }
    fn state(&self) -> tree::State {
        self.0.as_widget().state()
    }
    fn children(&self) -> Vec<Tree> {
        self.0.as_widget().children()
    }
    fn diff(&self, tree: &mut Tree) {
        self.0.as_widget().diff(tree)
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.0.as_widget_mut().layout(tree, renderer, limits)
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        self.0.as_widget_mut().update(
            tree, event, layout, POINTER, renderer, clipboard, shell, viewport,
        );
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.0
            .as_widget()
            .draw(tree, renderer, theme, style, layout, POINTER, viewport);
    }
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Msg, Theme, Renderer>> {
        self.0
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}
