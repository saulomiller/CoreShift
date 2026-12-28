//! Animações locais de botões, interruptores e listas suspensas. Nenhum timer ou assinatura global.
use crate::{model::Msg, ui::El};
use iced::{
    Animation, Border, Color, Event, Length, Point, Rectangle, Renderer, Size, Theme,
    Transformation, Vector,
    advanced::{
        Clipboard, Layout, Overlay, Renderer as _, Shell, Widget, layout, mouse, overlay, renderer,
        widget::{Operation, Tree, tree},
    },
    animation::Easing,
    color, keyboard,
    time::{Duration, Instant},
    window,
};

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Button { press_scale: f32 },
    #[allow(dead_code)]
    Dropdown,
}

pub fn animate<'a>(button: impl Into<El<'a>>, enabled: bool, radius: f32) -> El<'a> {
    let press_scale = if radius > 0.0 { 0.97 } else { 1.0 };
    wrap(button, enabled, radius, Kind::Button { press_scale })
}

pub fn row_action<'a>(button: impl Into<El<'a>>, enabled: bool, radius: f32) -> El<'a> {
    wrap(
        button,
        enabled,
        radius,
        Kind::Button { press_scale: 0.992 },
    )
}

pub fn dropdown_menu<'a>(
    trigger: impl Into<El<'a>>,
    menu: impl Into<El<'a>>,
    max_height: f32,
    enabled: bool,
    radius: f32,
) -> El<'a> {
    El::new(CustomDropdown {
        trigger: trigger.into(),
        menu: menu.into(),
        max_height,
        animate: enabled,
        radius,
    })
}

pub fn toggle<'a>(
    is_toggled: bool,
    on_toggle: impl Fn(bool) -> Msg + 'a,
    enabled: bool,
) -> El<'a> {
    El::new(Switch {
        is_toggled,
        on_toggle: Box::new(on_toggle),
        enabled,
    })
}

pub fn brand_logo<'a>(listening: bool, playing: bool, enabled: bool) -> El<'a> {
    El::new(BrandLogo {
        arc: crate::art::logo_arc().into(),
        listening,
        playing,
        enabled,
    })
}

pub fn nav_rail<'a>(list: impl Into<El<'a>>, active: usize, enabled: bool) -> El<'a> {
    El::new(NavRail {
        list: list.into(),
        active,
        enabled,
    })
}

pub fn drawer<'a>(
    open: bool,
    sidebar: impl Into<El<'a>>,
    on_close: Msg,
    enabled: bool,
) -> El<'a> {
    El::new(Drawer {
        open,
        sidebar: sidebar.into(),
        on_close,
        enabled,
    })
}

fn wrap<'a>(child: impl Into<El<'a>>, enabled: bool, radius: f32, kind: Kind) -> El<'a> {
    let child = child.into();
    if !enabled {
        return child;
    }
    El::new(Animated {
        child,
        radius,
        kind,
        animate: true,
    })
}

struct Animated<'a> {
    child: El<'a>,
    radius: f32,
    kind: Kind,
    animate: bool,
}

fn hover_transition() -> Animation<bool> {
    Animation::new(false)
        .duration(Duration::from_millis(120))
        .easing(Easing::EaseOutCubic)
}

fn press_transition() -> Animation<bool> {
    Animation::new(false)
        .duration(Duration::from_millis(125))
        .easing(Easing::EaseOutCubic)
}

fn menu_transition() -> Animation<bool> {
    Animation::new(false)
        .duration(Duration::from_millis(150))
        .easing(Easing::EaseOutCubic)
}

fn toggle_transition(initial: bool) -> Animation<bool> {
    Animation::new(initial)
        .duration(Duration::from_millis(150))
        .easing(Easing::EaseOutCubic)
}

fn scale_around(anchor: Point, scale: f32) -> Transformation {
    Transformation::translate(anchor.x, anchor.y)
        * Transformation::scale(scale)
        * Transformation::translate(-anchor.x, -anchor.y)
}

fn mix_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::from_rgba(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

struct MotionState {
    hover: Animation<bool>,
    press: Animation<bool>,
    menu: Animation<bool>,
    pressed: bool,
    menu_open: bool,
    pointer_open: bool,
    menu_pending: bool,
}

impl MotionState {
    fn new() -> Self {
        Self {
            hover: hover_transition(),
            press: press_transition(),
            menu: menu_transition(),
            pressed: false,
            menu_open: false,
            pointer_open: false,
            menu_pending: false,
        }
    }

    fn is_animating(&self, now: Instant) -> bool {
        self.hover.is_animating(now)
            || self.press.is_animating(now)
            || self.menu_pending
            || (self.menu_open && self.menu.is_animating(now))
    }
}

impl Widget<Msg, Theme, Renderer> for Animated<'_> {
    fn size(&self) -> Size<Length> {
        self.child.as_widget().size()
    }
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<MotionState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(MotionState::new())
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.child)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.child));
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.child
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.child
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.child.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        let over = cursor.is_over(layout.bounds()) && cursor.is_over(*viewport);
        let state = tree.state.downcast_mut::<MotionState>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if over => {
                let now = Instant::now();
                state.pressed = true;
                state.press.go_mut(true, now);
                if matches!(self.kind, Kind::Dropdown) {
                    state.pointer_open = true;
                    state.menu_pending = true;
                }
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Window(window::Event::Unfocused)
                if state.pressed =>
            {
                let now = Instant::now();
                state.pressed = false;
                state.press.go_mut(false, now);
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) => {
                let now = Instant::now();
                if state.hover.value() != over {
                    state.hover.go_mut(over, now);
                    shell.request_redraw();
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed { .. })
                if matches!(self.kind, Kind::Dropdown) =>
            {
                state.pointer_open = false;
                state.menu_pending = false;
            }
            _ => {}
        }

        self.child.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );

        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let state = tree.state.downcast_mut::<MotionState>();
            state.hover.go_mut(over, *now);
            let pending = std::mem::take(&mut state.menu_pending);
            if pending || state.is_animating(*now) {
                shell.request_redraw_at(*now + Duration::from_millis(16));
            }
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<MotionState>();
        let now = Instant::now();
        let target_scale = match self.kind {
            Kind::Button { press_scale } => press_scale,
            Kind::Dropdown => 0.985,
        };
        let scale = state.press.interpolate(1.0_f32, target_scale, now);
        let max_alpha = match self.kind {
            Kind::Button { .. } => 0.085,
            Kind::Dropdown => 0.06,
        };
        let alpha = state.hover.interpolate(0.0_f32, max_alpha, now);
        let bounds = layout.bounds();

        let paint = |renderer: &mut Renderer| {
            self.child.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                layout,
                cursor,
                viewport,
            );
            if alpha > 0.0 {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds,
                        border: iced::border::rounded(self.radius),
                        ..Default::default()
                    },
                    Color::from_rgba(1., 1., 1., alpha),
                );
            }
        };

        if (1.0 - scale).abs() > 0.0005 {
            renderer.with_transformation(scale_around(bounds.center(), scale), paint);
        } else {
            paint(renderer);
        }
    }
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Msg, Theme, Renderer>> {
        let state = tree.state.downcast_mut::<MotionState>();
        let inner = self.child.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        );
        match (self.kind, inner) {
            (Kind::Dropdown, Some(inner)) => {
                if !state.menu_open {
                    state.menu_open = true;
                    state.menu_pending = false;
                    if self.animate && state.pointer_open {
                        state.menu = menu_transition();
                        state.menu.go_mut(true, Instant::now());
                    } else {
                        state.menu = Animation::new(true);
                    }
                }
                let trigger = layout.bounds() + translation;
                Some(overlay::Element::new(Box::new(MenuOverlay {
                    inner,
                    menu: &mut state.menu,
                    trigger,
                })))
            }
            (Kind::Dropdown, None) => {
                state.menu_open = false;
                state.menu_pending = false;
                state.menu = menu_transition();
                None
            }
            (_, other) => other,
        }
    }
}

struct CustomDropdown<'a> {
    trigger: El<'a>,
    menu: El<'a>,
    max_height: f32,
    animate: bool,
    radius: f32,
}

struct CustomDropdownState {
    open: bool,
    pressed_in_menu: bool,
    hover: Animation<bool>,
    press: Animation<bool>,
    menu_anim: Animation<bool>,
    hovered: bool,
    pressed: bool,
}

impl Default for CustomDropdownState {
    fn default() -> Self {
        Self {
            open: false,
            pressed_in_menu: false,
            hover: hover_transition(),
            press: press_transition(),
            menu_anim: menu_transition(),
            hovered: false,
            pressed: false,
        }
    }
}

impl Widget<Msg, Theme, Renderer> for CustomDropdown<'_> {
    fn size(&self) -> Size<Length> {
        self.trigger.as_widget().size()
    }
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<CustomDropdownState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(CustomDropdownState::default())
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.trigger), Tree::new(&self.menu)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.trigger, &self.menu]);
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.trigger
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<CustomDropdownState>();
        let bounds = layout.bounds();
        let over = cursor.is_over(bounds);
        let now = Instant::now();

        if self.animate && over != state.hovered {
            state.hovered = over;
            state.hover.go_mut(over, now);
            shell.request_redraw();
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if over {
                    state.pressed = true;
                    if self.animate {
                        state.press.go_mut(true, now);
                    }
                    state.open = !state.open;
                    state.pressed_in_menu = false;
                    if state.open {
                        if self.animate {
                            state.menu_anim = menu_transition();
                            state.menu_anim.go_mut(true, now);
                        } else {
                            state.menu_anim = Animation::new(true);
                        }
                    }
                    shell.capture_event();
                    shell.request_redraw();
                    return;
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.pressed => {
                state.pressed = false;
                if self.animate {
                    state.press.go_mut(false, now);
                    shell.request_redraw();
                }
            }
            Event::Keyboard(iced::keyboard::Event::KeyPressed {
                key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                ..
            }) if state.open => {
                state.open = false;
                shell.capture_event();
                shell.request_redraw();
                return;
            }
            Event::Window(window::Event::RedrawRequested(frame_now)) if self.animate => {
                if state.hover.is_animating(*frame_now) || state.press.is_animating(*frame_now) {
                    shell.request_redraw_at(*frame_now + Duration::from_millis(16));
                }
            }
            _ => {}
        }

        self.trigger.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }
    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<CustomDropdownState>();
        let bounds = layout.bounds();
        let now = Instant::now();
        let hover = if self.animate {
            state.hover.interpolate(0.0_f32, 1.0, now)
        } else {
            0.0
        };
        let press = if self.animate {
            state.press.interpolate(0.0_f32, 1.0, now)
        } else {
            0.0
        };
        let scale = 1.0 - (1.0 - 0.985) * press;
        let paint = |renderer: &mut Renderer| {
            self.trigger.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                layout,
                cursor,
                viewport,
            );
            if state.open {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds,
                        border: iced::Border {
                            color: theme.palette().primary,
                            width: 1.0,
                            radius: self.radius.into(),
                        },
                        ..Default::default()
                    },
                    Color::TRANSPARENT,
                );
            } else if hover > 0.005 {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds,
                        border: iced::border::rounded(self.radius),
                        ..Default::default()
                    },
                    Color::from_rgba(1., 1., 1., 0.055 * hover),
                );
            }
        };
        if (1.0 - scale).abs() > 0.0005 {
            renderer.with_transformation(scale_around(bounds.center(), scale), paint);
        } else {
            paint(renderer);
        }
    }
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        _renderer: &Renderer,
        _viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Msg, Theme, Renderer>> {
        let state = tree.state.downcast_mut::<CustomDropdownState>();
        if !state.open {
            return None;
        }
        let trigger = layout.bounds() + translation;
        let menu_tree = &mut tree.children[1];
        Some(overlay::Element::new(Box::new(CustomDropdownOverlay {
            menu: &mut self.menu,
            tree: menu_tree,
            open: &mut state.open,
            pressed_in_menu: &mut state.pressed_in_menu,
            menu_anim: &mut state.menu_anim,
            trigger,
            max_height: self.max_height,
            animate: self.animate,
        })))
    }
}

struct CustomDropdownOverlay<'a, 'b> {
    menu: &'b mut El<'a>,
    tree: &'b mut Tree,
    open: &'b mut bool,
    pressed_in_menu: &'b mut bool,
    menu_anim: &'b mut Animation<bool>,
    trigger: Rectangle,
    max_height: f32,
    animate: bool,
}

impl Overlay<Msg, Theme, Renderer> for CustomDropdownOverlay<'_, '_> {
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        let space_below = (bounds.height - (self.trigger.y + self.trigger.height) - 8.0).max(0.0);
        let space_above = (self.trigger.y - 8.0).max(0.0);
        let open_below = space_below >= space_above || space_below >= self.max_height;
        let avail_h = if open_below { space_below } else { space_above }.min(self.max_height);
        let limits = layout::Limits::new(
            Size::new(self.trigger.width, 0.0),
            Size::new(self.trigger.width, avail_h.max(40.0)),
        );
        let node = self.menu.as_widget_mut().layout(self.tree, renderer, &limits);
        let size = node.size();
        let y = if open_below {
            self.trigger.y + self.trigger.height + 4.0
        } else {
            (self.trigger.y - size.height - 4.0).max(4.0)
        };
        let x = self
            .trigger
            .x
            .min((bounds.width - size.width - 4.0).max(0.0));
        node.move_to(Point::new(x, y))
    }
    fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        let bounds = layout.bounds();
        let t = if self.animate {
            self.menu_anim.interpolate(0.0_f32, 1.0, Instant::now())
        } else {
            1.0
        };
        let clip = if t >= 0.999 {
            bounds
        } else {
            let opens_below = bounds.y >= self.trigger.y;
            let reveal = (0.18 + 0.82 * t).clamp(0.0, 1.0);
            let h = (bounds.height * reveal).max(1.0);
            Rectangle {
                x: bounds.x,
                y: if opens_below {
                    bounds.y
                } else {
                    bounds.y + bounds.height - h
                },
                width: bounds.width,
                height: h,
            }
        };
        renderer.with_layer(clip, |renderer| {
            self.menu
                .as_widget()
                .draw(self.tree, renderer, theme, style, layout, cursor, &clip);
        });
    }
    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
    ) {
        let bounds = layout.bounds();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if !cursor.is_over(bounds) {
                    *self.open = false;
                    *self.pressed_in_menu = false;
                    if !cursor.is_over(self.trigger) {
                        shell.capture_event();
                    }
                    shell.request_redraw();
                    return;
                }
                // Clique na área de itens (fora da barra de rolagem à direita).
                if let Some(pos) = cursor.position() {
                    *self.pressed_in_menu = pos.x < bounds.x + bounds.width - 12.0;
                }
            }
            Event::Keyboard(iced::keyboard::Event::KeyPressed {
                key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                ..
            }) => {
                *self.open = false;
                shell.capture_event();
                shell.request_redraw();
                return;
            }
            Event::Window(window::Event::RedrawRequested(now))
                if self.animate && self.menu_anim.is_animating(*now) =>
            {
                shell.request_redraw_at(*now + Duration::from_millis(16));
            }
            _ => {}
        }

        self.menu.as_widget_mut().update(
            self.tree,
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            &bounds,
        );

        if matches!(
            event,
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
        ) {
            if *self.pressed_in_menu
                && let Some(pos) = cursor.position()
                && bounds.contains(pos)
                && pos.x < bounds.x + bounds.width - 12.0
            {
                *self.open = false;
                shell.request_redraw();
            }
            *self.pressed_in_menu = false;
        }
    }
    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let bounds = layout.bounds();
        self.menu
            .as_widget()
            .mouse_interaction(self.tree, layout, cursor, &bounds, renderer)
    }
}

struct MenuOverlay<'a> {
    inner: overlay::Element<'a, Msg, Theme, Renderer>,
    menu: &'a mut Animation<bool>,
    trigger: Rectangle,
}

impl MenuOverlay<'_> {
    // Recorte estritamente dentro dos limites do menu evita rastros no renderizador tiny-skia.
    fn clip_rect(&self, bounds: Rectangle, t: f32) -> Rectangle {
        let opens_below = bounds.y >= self.trigger.y;
        let reveal = (0.18 + 0.82 * t).clamp(0.0, 1.0);
        let clip_height = (bounds.height * reveal).max(1.0);
        let clip_y = if opens_below {
            bounds.y
        } else {
            bounds.y + bounds.height - clip_height
        };
        Rectangle {
            x: bounds.x,
            y: clip_y,
            width: bounds.width,
            height: clip_height,
        }
    }
}

impl Overlay<Msg, Theme, Renderer> for MenuOverlay<'_> {
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        self.inner.as_overlay_mut().layout(renderer, bounds)
    }
    fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        let now = Instant::now();
        let t = self.menu.interpolate(0.0_f32, 1.0, now);
        // Sempre recorta o menu dentro de layout.bounds() para impedir que itens
        // rolados do Scrollable vazem para fora da borda do dropdown no tiny-skia.
        let clip = if t >= 0.999 {
            layout.bounds()
        } else {
            self.clip_rect(layout.bounds(), t)
        };
        renderer.with_layer(clip, |renderer| {
            self.inner
                .as_overlay()
                .draw(renderer, theme, style, layout, cursor);
        });
    }
    fn operate(
        &mut self,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.inner
            .as_overlay_mut()
            .operate(layout, renderer, operation);
    }
    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
    ) {
        self.inner
            .as_overlay_mut()
            .update(event, layout, cursor, renderer, clipboard, shell);
        if let Event::Window(window::Event::RedrawRequested(now)) = event
            && self.menu.is_animating(*now)
        {
            shell.request_redraw_at(*now + Duration::from_millis(16));
        }
    }
    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.inner
            .as_overlay()
            .mouse_interaction(layout, cursor, renderer)
    }
    fn overlay<'b>(
        &'b mut self,
        layout: Layout<'b>,
        renderer: &Renderer,
    ) -> Option<overlay::Element<'b, Msg, Theme, Renderer>> {
        self.inner.as_overlay_mut().overlay(layout, renderer)
    }
    fn index(&self) -> f32 {
        self.inner.as_overlay().index()
    }
}

struct Switch<'a> {
    is_toggled: bool,
    on_toggle: Box<dyn Fn(bool) -> Msg + 'a>,
    enabled: bool,
}

struct SwitchState {
    slide: Animation<bool>,
    hover: Animation<bool>,
    press: Animation<bool>,
    pressed: bool,
}

impl SwitchState {
    fn new(initial: bool) -> Self {
        Self {
            slide: toggle_transition(initial),
            hover: hover_transition(),
            press: press_transition(),
            pressed: false,
        }
    }

    fn is_animating(&self, now: Instant) -> bool {
        self.slide.is_animating(now) || self.hover.is_animating(now) || self.press.is_animating(now)
    }
}

impl Widget<Msg, Theme, Renderer> for Switch<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(44.0), Length::Fixed(22.0))
    }
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<SwitchState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(SwitchState::new(self.is_toggled))
    }
    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, 44.0, 22.0)
    }
    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        let over = cursor.is_over(layout.bounds()) && cursor.is_over(*viewport);
        let state = tree.state.downcast_mut::<SwitchState>();
        let now = Instant::now();

        if self.enabled {
            if state.slide.value() != self.is_toggled {
                state.slide.go_mut(self.is_toggled, now);
                shell.request_redraw();
            }
        } else if state.slide.value() != self.is_toggled || state.slide.is_animating(now) {
            state.slide = Animation::new(self.is_toggled);
        }

        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if over => {
                state.pressed = true;
                if self.enabled {
                    state.press.go_mut(true, now);
                    state.slide.go_mut(!self.is_toggled, now);
                    shell.request_redraw_at(now + Duration::from_millis(16));
                }
                shell.publish((self.on_toggle)(!self.is_toggled));
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Window(window::Event::Unfocused)
                if state.pressed =>
            {
                state.pressed = false;
                if self.enabled {
                    state.press.go_mut(false, now);
                }
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) => {
                if self.enabled {
                    if state.hover.value() != over {
                        state.hover.go_mut(over, now);
                        shell.request_redraw();
                    }
                } else {
                    state.hover = Animation::new(over);
                }
            }
            Event::Window(window::Event::RedrawRequested(frame_now)) if self.enabled => {
                state.hover.go_mut(over, *frame_now);
                if state.is_animating(*frame_now) {
                    shell.request_redraw_at(*frame_now + Duration::from_millis(16));
                }
            }
            _ => {}
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<SwitchState>();
        let bounds = layout.bounds();
        let now = Instant::now();
        let (progress, hover, press) = if self.enabled {
            (
                state.slide.interpolate(0.0_f32, 1.0, now),
                state.hover.interpolate(0.0_f32, 1.0, now),
                state.press.interpolate(0.0_f32, 1.0, now),
            )
        } else {
            (
                if self.is_toggled { 1.0 } else { 0.0 },
                if cursor.is_over(bounds) { 1.0 } else { 0.0 },
                0.0,
            )
        };

        let primary = theme.palette().primary;
        let off_bg = mix_color(color!(0x454545), color!(0x686868), hover);
        let on_bg = mix_color(primary, Color::WHITE, 0.22 * hover);
        let track_bg = mix_color(off_bg, on_bg, progress);
        let border_alpha = (1.0 - progress).clamp(0.0, 1.0);
        let border_color = Color {
            a: border_alpha,
            ..color!(0x747474)
        };

        let radius = bounds.height / 2.0;
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: Border {
                    color: border_color,
                    width: if border_alpha > 0.01 { 1.0 } else { 0.0 },
                    radius: radius.into(),
                },
                ..Default::default()
            },
            track_bg,
        );

        let pad = (bounds.height * 0.14).round();
        let base_d = bounds.height - pad * 2.0;
        let stretch = 3.0 * press;
        let thumb_w = base_d + stretch;
        let travel = (bounds.width - pad * 2.0 - thumb_w).max(0.0);
        let thumb_x = bounds.x + pad + travel * progress;
        let thumb_y = bounds.y + pad;
        let thumb_color = mix_color(color!(0xf2f2f2), color!(0x111111), progress);

        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle {
                    x: thumb_x,
                    y: thumb_y,
                    width: thumb_w,
                    height: base_d,
                },
                border: iced::border::rounded(base_d / 2.0),
                ..Default::default()
            },
            thumb_color,
        );
    }
}

struct BrandLogo<'a> {
    arc: El<'a>,
    listening: bool,
    playing: bool,
    enabled: bool,
}

struct BrandState {
    hover: Animation<bool>,
    listening: Animation<bool>,
    playing: Animation<bool>,
}

impl BrandState {
    fn new(listening: bool, playing: bool) -> Self {
        Self {
            hover: Animation::new(false)
                .duration(Duration::from_millis(160))
                .easing(Easing::EaseOutCubic),
            listening: Animation::new(listening)
                .duration(Duration::from_millis(220))
                .easing(Easing::EaseOutCubic),
            playing: Animation::new(playing)
                .duration(Duration::from_millis(220))
                .easing(Easing::EaseOutCubic),
        }
    }

    fn is_animating(&self, now: Instant) -> bool {
        self.hover.is_animating(now)
            || self.listening.is_animating(now)
            || self.playing.is_animating(now)
    }
}

impl Widget<Msg, Theme, Renderer> for BrandLogo<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(36.0), Length::Fixed(36.0))
    }
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<BrandState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(BrandState::new(self.listening, self.playing))
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.arc)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.arc));
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.arc
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        let over = cursor.is_over(layout.bounds()) && cursor.is_over(*viewport);
        let state = tree.state.downcast_mut::<BrandState>();
        let now = Instant::now();

        if self.enabled {
            if state.listening.value() != self.listening {
                state.listening.go_mut(self.listening, now);
                shell.request_redraw();
            }
            if state.playing.value() != self.playing {
                state.playing.go_mut(self.playing, now);
                shell.request_redraw();
            }
        } else {
            state.listening = Animation::new(self.listening);
            state.playing = Animation::new(self.playing);
            state.hover = Animation::new(false);
        }

        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft)
                if self.enabled =>
            {
                if state.hover.value() != over {
                    state.hover.go_mut(over, now);
                    shell.request_redraw();
                }
            }
            Event::Window(window::Event::RedrawRequested(frame_now)) if self.enabled => {
                state.hover.go_mut(over, *frame_now);
                if state.is_animating(*frame_now) {
                    shell.request_redraw_at(*frame_now + Duration::from_millis(16));
                }
            }
            _ => {}
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.arc.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );

        let state = tree.state.downcast_ref::<BrandState>();
        let now = Instant::now();
        let (hover, live, active) = if self.enabled {
            (
                state.hover.interpolate(0.0_f32, 1.0, now),
                state.listening.interpolate(0.0_f32, 1.0, now),
                state.playing.interpolate(0.0_f32, 1.0, now),
            )
        } else {
            (
                0.0,
                if self.listening { 1.0 } else { 0.0 },
                if self.playing { 1.0 } else { 0.0 },
            )
        };

        let bounds = layout.bounds();
        let unit = bounds.width / 40.0;
        let shift_x = (-1.4 * (1.0 - live) + 1.5 * active + 2.0 * hover) * unit;
        let grow = (0.7 * hover + 0.4 * active) * unit;
        let core_size = 13.0 * unit + grow;
        let core_x = bounds.x + 17.5 * unit + shift_x - grow * 0.5;
        let core_y = bounds.y + 13.5 * unit - grow * 0.5;
        let core_radius = 4.2 * unit;

        let primary = theme.palette().primary;
        let base_tint = mix_color(color!(0x747474), primary, live);
        let core_color = mix_color(base_tint, Color::WHITE, 0.16 * hover);

        if active > 0.01 {
            let halo_pad = 2.4 * unit;
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: core_x - halo_pad,
                        y: core_y - halo_pad,
                        width: core_size + halo_pad * 2.0,
                        height: core_size + halo_pad * 2.0,
                    },
                    border: iced::border::rounded(core_radius + halo_pad * 0.6),
                    ..Default::default()
                },
                Color {
                    a: 0.22 * active,
                    ..primary
                },
            );
        }

        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle {
                    x: core_x,
                    y: core_y,
                    width: core_size,
                    height: core_size,
                },
                border: iced::border::rounded(core_radius),
                ..Default::default()
            },
            core_color,
        );

        let notch_d = 4.8 * unit;
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle {
                    x: core_x + (core_size - notch_d) * 0.5,
                    y: core_y + (core_size - notch_d) * 0.5,
                    width: notch_d,
                    height: notch_d,
                },
                border: iced::border::rounded(notch_d * 0.5),
                ..Default::default()
            },
            color!(0x090909),
        );
    }
}

struct NavRail<'a> {
    list: El<'a>,
    active: usize,
    enabled: bool,
}

struct NavRailState {
    pos: Animation<f32>,
}

impl NavRailState {
    fn new(active: usize) -> Self {
        Self {
            pos: Animation::new(active as f32)
                .duration(Duration::from_millis(180))
                .easing(Easing::EaseOutCubic),
        }
    }
}

impl Widget<Msg, Theme, Renderer> for NavRail<'_> {
    fn size(&self) -> Size<Length> {
        self.list.as_widget().size()
    }
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<NavRailState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(NavRailState::new(self.active))
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.list)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.list));
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.list
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.list
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.list.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<NavRailState>();
        let target = self.active as f32;
        let now = Instant::now();
        if self.enabled {
            if (state.pos.value() - target).abs() > 0.001 {
                state.pos.go_mut(target, now);
                shell.request_redraw();
            }
        } else if (state.pos.value() - target).abs() > 0.001 || state.pos.is_animating(now) {
            state.pos = Animation::new(target);
        }

        self.list.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );

        if let Event::Window(window::Event::RedrawRequested(frame_now)) = event
            && self.enabled
            && state.pos.is_animating(*frame_now)
        {
            shell.request_redraw_at(*frame_now + Duration::from_millis(16));
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<NavRailState>();
        let pos = if self.enabled {
            state.pos.interpolate_with(|v| v, Instant::now())
        } else {
            self.active as f32
        };

        let items: Vec<Rectangle> = layout.children().map(|child| child.bounds()).collect();
        let active_rect = if !items.is_empty() {
            let max_idx = (items.len() - 1) as f32;
            let clamped = pos.clamp(0.0, max_idx);
            let lo = clamped.floor() as usize;
            let hi = clamped.ceil() as usize;
            let frac = clamped - lo as f32;
            let a = items[lo];
            let b = items[hi];
            Some(Rectangle {
                x: a.x,
                y: a.y + (b.y - a.y) * frac,
                width: a.width,
                height: a.height + (b.height - a.height) * frac,
            })
        } else {
            None
        };

        let primary = theme.palette().primary;
        if let Some(rect) = active_rect {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: rect.x + 8.0,
                        y: rect.y,
                        width: (rect.width - 16.0).max(0.0),
                        height: rect.height,
                    },
                    border: iced::border::rounded(9.0),
                    ..Default::default()
                },
                mix_color(color!(0x090909), primary, 0.13),
            );
        }

        self.list.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );

        if let Some(rect) = active_rect {
            let bar_h = 20.0_f32.min(rect.height);
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: rect.x + 1.0,
                        y: rect.y + (rect.height - bar_h) * 0.5,
                        width: 3.0,
                        height: bar_h,
                    },
                    border: iced::border::rounded(1.5),
                    ..Default::default()
                },
                primary,
            );
        }
    }
}

struct Drawer<'a> {
    open: bool,
    sidebar: El<'a>,
    on_close: Msg,
    enabled: bool,
}

struct DrawerState {
    progress: Animation<bool>,
}

impl DrawerState {
    fn new(open: bool) -> Self {
        Self {
            progress: Animation::new(open)
                .duration(Duration::from_millis(190))
                .easing(Easing::EaseOutCubic),
        }
    }
}

impl Widget<Msg, Theme, Renderer> for Drawer<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<DrawerState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(DrawerState::new(self.open))
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.sidebar)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.sidebar));
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let max = limits.max();
        let child = self
            .sidebar
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(max, vec![child])
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if self.open
            && let Some(child_layout) = layout.children().next()
        {
            self.sidebar.as_widget_mut().operate(
                &mut tree.children[0],
                child_layout,
                renderer,
                operation,
            );
        }
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if !self.open {
            return mouse::Interaction::None;
        }
        if let Some(child_layout) = layout.children().next()
            && cursor.is_over(child_layout.bounds())
        {
            return self.sidebar.as_widget().mouse_interaction(
                &tree.children[0],
                child_layout,
                cursor,
                viewport,
                renderer,
            );
        }
        mouse::Interaction::Pointer
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<DrawerState>();
        let now = Instant::now();
        if self.enabled {
            if state.progress.value() != self.open {
                state.progress = state
                    .progress
                    .clone()
                    .duration(Duration::from_millis(if self.open { 195 } else { 155 }));
                state.progress.go_mut(self.open, now);
                shell.request_redraw();
            }
        } else if state.progress.value() != self.open || state.progress.is_animating(now) {
            state.progress = Animation::new(self.open);
        }

        if let Event::Window(window::Event::RedrawRequested(frame_now)) = event
            && self.enabled
            && state.progress.is_animating(*frame_now)
        {
            shell.request_redraw_at(*frame_now + Duration::from_millis(16));
        }

        if !self.open {
            return;
        }

        if let Some(child_layout) = layout.children().next() {
            let over_sidebar = cursor.is_over(child_layout.bounds());
            if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event
                && !over_sidebar
                && cursor.is_over(layout.bounds())
            {
                shell.publish(self.on_close.clone());
                shell.capture_event();
                return;
            }
            self.sidebar.as_widget_mut().update(
                &mut tree.children[0],
                event,
                child_layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
            if matches!(
                event,
                Event::Mouse(
                    mouse::Event::ButtonPressed(_)
                        | mouse::Event::ButtonReleased(_)
                        | mouse::Event::WheelScrolled { .. }
                )
            ) {
                shell.capture_event();
            }
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<DrawerState>();
        let t = if self.enabled {
            state.progress.interpolate(0.0_f32, 1.0, Instant::now())
        } else if self.open {
            1.0
        } else {
            0.0
        };
        if t <= 0.001 {
            return;
        }
        let bounds = layout.bounds();
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                ..Default::default()
            },
            Color::from_rgba(0., 0., 0., 0.56 * t),
        );
        if let Some(child_layout) = layout.children().next() {
            let panel_w = child_layout.bounds().width;
            let offset_x = -panel_w * (1.0 - t);
            let paint = |renderer: &mut Renderer| {
                self.sidebar.as_widget().draw(
                    &tree.children[0],
                    renderer,
                    theme,
                    style,
                    child_layout,
                    cursor,
                    viewport,
                );
            };
            if offset_x.abs() > 0.25 {
                renderer.with_transformation(Transformation::translate(offset_x, 0.0), paint);
            } else {
                paint(renderer);
            }
        }
    }
}

pub fn titlebar_drag<'a>(content: impl Into<El<'a>>) -> El<'a> {
    El::new(TitlebarDrag {
        content: content.into(),
    })
}

pub fn window_resize_frame<'a>(content: impl Into<El<'a>>, enabled: bool) -> El<'a> {
    El::new(WindowResizeFrame {
        content: content.into(),
        enabled,
    })
}

#[derive(Default)]
struct TitlebarDragState {
    last_click: Option<(Instant, Point)>,
}

struct TitlebarDrag<'a> {
    content: El<'a>,
}

impl<'a> Widget<Msg, Theme, Renderer> for TitlebarDrag<'a> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<TitlebarDragState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(TitlebarDragState::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        if shell.is_event_captured() {
            return;
        }
        let Some(pos) = cursor.position_in(layout.bounds()) else {
            return;
        };
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let state = tree.state.downcast_mut::<TitlebarDragState>();
                let now = Instant::now();
                let is_double = state.last_click.is_some_and(|(t, p)| {
                    now.saturating_duration_since(t) <= Duration::from_millis(360)
                        && (p.x - pos.x).abs() <= 6.0
                        && (p.y - pos.y).abs() <= 6.0
                });
                if is_double {
                    state.last_click = None;
                    shell.publish(Msg::WindowToggleMaximize);
                } else {
                    state.last_click = Some((now, pos));
                    shell.publish(Msg::WindowDrag);
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                shell.publish(Msg::WindowSystemMenu);
                shell.capture_event();
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Msg, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

struct WindowResizeFrame<'a> {
    content: El<'a>,
    enabled: bool,
}

fn hit_resize_direction(bounds: Rectangle, pos: Point) -> Option<window::Direction> {
    const EDGE: f32 = 5.0;
    const CORNER: f32 = 10.0;
    let left = pos.x - bounds.x;
    let right = (bounds.x + bounds.width) - pos.x;
    let top = pos.y - bounds.y;
    let bottom = (bounds.y + bounds.height) - pos.y;
    if left < 0.0 || right < 0.0 || top < 0.0 || bottom < 0.0 {
        return None;
    }
    let on_n = top <= EDGE;
    let on_s = bottom <= EDGE;
    let on_w = left <= EDGE;
    let on_e = right <= EDGE;
    if !(on_n || on_s || on_w || on_e) {
        return None;
    }
    let near_n = top <= CORNER;
    let near_s = bottom <= CORNER;
    let near_w = left <= CORNER;
    let near_e = right <= CORNER;
    if near_n && near_w {
        Some(window::Direction::NorthWest)
    } else if near_n && near_e {
        Some(window::Direction::NorthEast)
    } else if near_s && near_w {
        Some(window::Direction::SouthWest)
    } else if near_s && near_e {
        Some(window::Direction::SouthEast)
    } else if on_n {
        Some(window::Direction::North)
    } else if on_s {
        Some(window::Direction::South)
    } else if on_w {
        Some(window::Direction::West)
    } else {
        Some(window::Direction::East)
    }
}

impl<'a> Widget<Msg, Theme, Renderer> for WindowResizeFrame<'a> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        if self.enabled
            && let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event
            && let Some(pos) = cursor.position()
            && let Some(dir) = hit_resize_direction(layout.bounds(), pos)
        {
            shell.publish(Msg::WindowResize(dir));
            shell.capture_event();
            return;
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if self.enabled
            && let Some(pos) = cursor.position()
            && let Some(dir) = hit_resize_direction(layout.bounds(), pos)
        {
            return match dir {
                window::Direction::North | window::Direction::South => {
                    mouse::Interaction::ResizingVertically
                }
                window::Direction::East | window::Direction::West => {
                    mouse::Interaction::ResizingHorizontally
                }
                window::Direction::NorthWest | window::Direction::SouthEast => {
                    mouse::Interaction::ResizingDiagonallyDown
                }
                window::Direction::NorthEast | window::Direction::SouthWest => {
                    mouse::Interaction::ResizingDiagonallyUp
                }
            };
        }
        self.content
            .as_widget()
            .mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Msg, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_finishes_and_reverses() {
        let now = Instant::now();
        let mut fade = hover_transition().go(true, now);
        let mid = now + Duration::from_millis(50);
        let alpha = fade.interpolate(0.0_f32, 1.0, mid);
        assert!(alpha > 0.0 && alpha < 1.0);
        fade.go_mut(false, mid);
        let end = mid + Duration::from_millis(130);
        assert!(!fade.is_animating(end));
        assert_eq!(fade.interpolate(0.0_f32, 1.0, end), 0.);
    }

    #[test]
    fn press_toggle_and_menu_transitions_settle_quickly() {
        let now = Instant::now();
        let press = press_transition().go(true, now);
        let mid = now + Duration::from_millis(40);
        let scale = press.interpolate(1.0_f32, 0.97, mid);
        assert!(scale > 0.97 && scale < 1.0);
        let end = now + Duration::from_millis(140);
        assert!(!press.is_animating(end));
        assert_eq!(press.interpolate(1.0_f32, 0.97, end), 0.97);

        let toggle = toggle_transition(false).go(true, now);
        let t_mid = now + Duration::from_millis(50);
        let t_val = toggle.interpolate(0.0_f32, 1.0, t_mid);
        assert!(t_val > 0.0 && t_val < 1.0);
        let t_end = now + Duration::from_millis(170);
        assert!(!toggle.is_animating(t_end));
        assert_eq!(toggle.interpolate(0.0_f32, 1.0, t_end), 1.0);

        let menu = menu_transition().go(true, now);
        let menu_mid = now + Duration::from_millis(60);
        let progress = menu.interpolate(0.0_f32, 1.0, menu_mid);
        assert!(progress > 0.0 && progress < 1.0);
        let menu_end = now + Duration::from_millis(170);
        assert!(!menu.is_animating(menu_end));
        assert_eq!(menu.interpolate(0.0_f32, 1.0, menu_end), 1.0);
    }

    #[test]
    fn scale_around_preserves_anchor() {
        let anchor = Point::new(120.0, 48.0);
        let transform = scale_around(anchor, 0.97);
        let mapped_anchor = anchor * transform;
        assert!((mapped_anchor.x - anchor.x).abs() < 0.001);
        assert!((mapped_anchor.y - anchor.y).abs() < 0.001);
        let edge = Point::new(220.0, 48.0) * transform;
        assert!((edge.x - 217.0).abs() < 0.001);
        assert!((edge.y - 48.0).abs() < 0.001);
    }

    #[test]
    fn resize_frame_detects_edges_corners_and_interior() {
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(1200.0, 800.0));
        assert!(matches!(
            hit_resize_direction(bounds, Point::new(2.0, 2.0)),
            Some(window::Direction::NorthWest)
        ));
        assert!(matches!(
            hit_resize_direction(bounds, Point::new(1198.0, 798.0)),
            Some(window::Direction::SouthEast)
        ));
        assert!(matches!(
            hit_resize_direction(bounds, Point::new(600.0, 2.0)),
            Some(window::Direction::North)
        ));
        assert!(matches!(
            hit_resize_direction(bounds, Point::new(1198.0, 400.0)),
            Some(window::Direction::East)
        ));
        assert!(hit_resize_direction(bounds, Point::new(400.0, 400.0)).is_none());
    }
}
