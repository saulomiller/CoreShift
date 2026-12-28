//! Ícone nativo na bandeja do Windows sem dependências extras nem polling em repouso.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Show,
    ToggleMonitor,
    TogglePlay,
    Quit,
}

#[cfg(windows)]
mod imp {
    use super::Event;
    use iced::futures::{SinkExt, channel::mpsc};
    use std::{
        ffi::c_void,
        ptr::{null, null_mut},
        sync::{
            Mutex, OnceLock,
            atomic::{AtomicBool, AtomicIsize, Ordering},
        },
        thread,
    };

    type Hwnd = isize;
    type Hinstance = isize;
    type Hicon = isize;
    type Hmenu = isize;
    type Lresult = isize;
    type Wparam = usize;
    type Lparam = isize;

    const WM_NULL: u32 = 0x0000;
    const WM_DESTROY: u32 = 0x0002;
    const WM_CLOSE: u32 = 0x0010;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_LBUTTONDBLCLK: u32 = 0x0203;
    const WM_RBUTTONUP: u32 = 0x0205;
    const WM_CONTEXTMENU: u32 = 0x007B;
    const WM_APP: u32 = 0x8000;
    const WM_TRAY: u32 = WM_APP + 1;
    const WM_SYNC: u32 = WM_APP + 2;

    const HWND_MESSAGE: Hwnd = -3;
    const NIM_ADD: u32 = 0x0000_0000;
    const NIM_MODIFY: u32 = 0x0000_0001;
    const NIM_DELETE: u32 = 0x0000_0002;
    const NIF_MESSAGE: u32 = 0x0000_0001;
    const NIF_ICON: u32 = 0x0000_0002;
    const NIF_TIP: u32 = 0x0000_0004;

    const MF_STRING: u32 = 0x0000_0000;
    const MF_SEPARATOR: u32 = 0x0000_0800;
    const TPM_RIGHTBUTTON: u32 = 0x0002;
    const TPM_RETURNCMD: u32 = 0x0100;
    const TPM_NONOTIFY: u32 = 0x0080;

    const CMD_SHOW: usize = 1001;
    const CMD_MONITOR: usize = 1002;
    const CMD_PLAY: usize = 1003;
    const CMD_QUIT: usize = 1004;

    const ICON_PNG: &[u8] = include_bytes!("../assets/icon-32.png");

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: Hwnd,
        message: u32,
        wparam: Wparam,
        lparam: Lparam,
        time: u32,
        pt: Point,
    }

    #[repr(C)]
    struct WndClassExW {
        cb_size: u32,
        style: u32,
        lpfn_wnd_proc: unsafe extern "system" fn(Hwnd, u32, Wparam, Lparam) -> Lresult,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: Hinstance,
        h_icon: Hicon,
        h_cursor: isize,
        hbr_background: isize,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
        h_icon_sm: Hicon,
    }

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    #[repr(C)]
    struct NotifyIconDataW {
        cb_size: u32,
        h_wnd: Hwnd,
        u_id: u32,
        u_flags: u32,
        u_callback_message: u32,
        h_icon: Hicon,
        sz_tip: [u16; 128],
        dw_state: u32,
        dw_state_mask: u32,
        sz_info: [u16; 256],
        u_timeout_or_version: u32,
        sz_info_title: [u16; 64],
        dw_info_flags: u32,
        guid_item: Guid,
        h_balloon_icon: Hicon,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> Hinstance;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassExW(lpwcx: *const WndClassExW) -> u16;
        fn CreateWindowExW(
            dw_ex_style: u32,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: u32,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            h_wnd_parent: Hwnd,
            h_menu: Hmenu,
            h_instance: Hinstance,
            lp_param: *mut c_void,
        ) -> Hwnd;
        fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: Wparam, lparam: Lparam) -> Lresult;
        fn DestroyWindow(hwnd: Hwnd) -> i32;
        fn GetMessageW(lp_msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
        fn TranslateMessage(lp_msg: *const Msg) -> i32;
        fn DispatchMessageW(lp_msg: *const Msg) -> Lresult;
        fn PostMessageW(hwnd: Hwnd, msg: u32, wparam: Wparam, lparam: Lparam) -> i32;
        fn PostQuitMessage(exit_code: i32);
        fn CreatePopupMenu() -> Hmenu;
        fn AppendMenuW(h_menu: Hmenu, u_flags: u32, u_id_new_item: usize, lp_new_item: *const u16) -> i32;
        fn SetMenuDefaultItem(h_menu: Hmenu, u_item: u32, f_by_pos: u32) -> i32;
        fn TrackPopupMenu(
            h_menu: Hmenu,
            u_flags: u32,
            x: i32,
            y: i32,
            n_reserved: i32,
            h_wnd: Hwnd,
            prc_rect: *const c_void,
        ) -> i32;
        fn DestroyMenu(h_menu: Hmenu) -> i32;
        fn GetCursorPos(lp_point: *mut Point) -> i32;
        fn SetForegroundWindow(hwnd: Hwnd) -> i32;
        fn CreateIconFromResourceEx(
            presbits: *const u8,
            dw_res_size: u32,
            f_icon: i32,
            dw_ver: u32,
            cx_desired: i32,
            cy_desired: i32,
            flags: u32,
        ) -> Hicon;
        fn DestroyIcon(h_icon: Hicon) -> i32;
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn Shell_NotifyIconW(dw_message: u32, lp_data: *const NotifyIconDataW) -> i32;
    }

    static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
    static TRAY_ICON: AtomicIsize = AtomicIsize::new(0);
    static LISTENING: AtomicBool = AtomicBool::new(true);
    static PLAYING: AtomicBool = AtomicBool::new(false);
    static SENDER: OnceLock<Mutex<Option<mpsc::Sender<Event>>>> = OnceLock::new();

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn fill_tip(buf: &mut [u16; 128], text: &str) {
        buf.fill(0);
        for (dst, ch) in buf.iter_mut().take(127).zip(text.encode_utf16()) {
            *dst = ch;
        }
    }

    fn tooltip_text() -> &'static str {
        if !LISTENING.load(Ordering::Relaxed) {
            "CoreShift · Monitoramento pausado"
        } else if PLAYING.load(Ordering::Relaxed) {
            "CoreShift · Partida em andamento"
        } else {
            "CoreShift · Aguardando um jogo"
        }
    }

    fn notify_data(hwnd: Hwnd, hicon: Hicon) -> NotifyIconDataW {
        let mut data = NotifyIconDataW {
            cb_size: std::mem::size_of::<NotifyIconDataW>() as u32,
            h_wnd: hwnd,
            u_id: 1,
            u_flags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            u_callback_message: WM_TRAY,
            h_icon: hicon,
            sz_tip: [0; 128],
            dw_state: 0,
            dw_state_mask: 0,
            sz_info: [0; 256],
            u_timeout_or_version: 0,
            sz_info_title: [0; 64],
            dw_info_flags: 0,
            guid_item: Guid {
                data1: 0,
                data2: 0,
                data3: 0,
                data4: [0; 8],
            },
            h_balloon_icon: 0,
        };
        fill_tip(&mut data.sz_tip, tooltip_text());
        data
    }

    fn emit(event: Event) {
        if let Some(lock) = SENDER.get()
            && let Ok(mut guard) = lock.lock()
            && let Some(tx) = guard.as_mut()
        {
            let _ = tx.try_send(event);
        }
    }

    unsafe fn show_menu(hwnd: Hwnd) {
        unsafe {
            let menu = CreatePopupMenu();
            if menu == 0 {
                return;
            }
            let open_label = wide("Abrir CoreShift");
            let monitor_label = wide(if LISTENING.load(Ordering::Relaxed) {
                "Pausar monitoramento"
            } else {
                "Ativar monitoramento"
            });
            let play_label = wide("Testar vídeo por 10 s ou cancelar teste");
            let quit_label = wide("Sair do CoreShift");

            AppendMenuW(menu, MF_STRING, CMD_SHOW, open_label.as_ptr());
            SetMenuDefaultItem(menu, CMD_SHOW as u32, 0);
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, CMD_MONITOR, monitor_label.as_ptr());
            AppendMenuW(menu, MF_STRING, CMD_PLAY, play_label.as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, CMD_QUIT, quit_label.as_ptr());

            let mut pt = Point { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            SetForegroundWindow(hwnd);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
                pt.x,
                pt.y,
                0,
                hwnd,
                null(),
            ) as usize;
            PostMessageW(hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);

            match cmd {
                CMD_SHOW => emit(Event::Show),
                CMD_MONITOR => emit(Event::ToggleMonitor),
                CMD_PLAY => emit(Event::TogglePlay),
                CMD_QUIT => emit(Event::Quit),
                _ => {}
            }
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: Hwnd,
        msg: u32,
        wparam: Wparam,
        lparam: Lparam,
    ) -> Lresult {
        unsafe {
            match msg {
                WM_TRAY => {
                    let code = (lparam as u32) & 0xFFFF;
                    match code {
                        WM_LBUTTONUP | WM_LBUTTONDBLCLK => emit(Event::Show),
                        WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
                        _ => {}
                    }
                    0
                }
                WM_SYNC => {
                    let hicon = TRAY_ICON.load(Ordering::Relaxed);
                    let data = notify_data(hwnd, hicon);
                    Shell_NotifyIconW(NIM_MODIFY, &data);
                    0
                }
                WM_CLOSE => {
                    let hicon = TRAY_ICON.swap(0, Ordering::Relaxed);
                    let data = notify_data(hwnd, hicon);
                    Shell_NotifyIconW(NIM_DELETE, &data);
                    if hicon != 0 {
                        DestroyIcon(hicon);
                    }
                    TRAY_HWND.store(0, Ordering::Relaxed);
                    DestroyWindow(hwnd);
                    0
                }
                WM_DESTROY => {
                    PostQuitMessage(0);
                    0
                }
                _ => DefWindowProcW(hwnd, msg, wparam, lparam),
            }
        }
    }

    pub fn subscription() -> iced::Subscription<Event> {
        iced::Subscription::run(worker)
    }

    fn worker() -> impl iced::futures::Stream<Item = Event> {
        iced::stream::channel(16, async move |mut output: mpsc::Sender<Event>| {
            let (tx, mut rx) = mpsc::channel(16);
            let slot = SENDER.get_or_init(|| Mutex::new(None));
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(tx);
            }
            if TRAY_HWND.load(Ordering::Relaxed) == 0 {
                let _ = thread::Builder::new()
                    .name("coreshift-tray".into())
                    .spawn(run_loop);
            }
            use iced::futures::StreamExt;
            while let Some(event) = rx.next().await {
                if output.send(event).await.is_err() {
                    break;
                }
            }
        })
    }

    fn run_loop() {
        unsafe {
            let hinst = GetModuleHandleW(null());
            let class_name = wide("CoreShiftTrayWindow");
            let wc = WndClassExW {
                cb_size: std::mem::size_of::<WndClassExW>() as u32,
                style: 0,
                lpfn_wnd_proc: wnd_proc,
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: hinst,
                h_icon: 0,
                h_cursor: 0,
                hbr_background: 0,
                lpsz_menu_name: null(),
                lpsz_class_name: class_name.as_ptr(),
                h_icon_sm: 0,
            };
            RegisterClassExW(&wc);
            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                class_name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                0,
                hinst,
                null_mut(),
            );
            if hwnd == 0 {
                return;
            }
            let hicon = CreateIconFromResourceEx(
                ICON_PNG.as_ptr(),
                ICON_PNG.len() as u32,
                1,
                0x0003_0000,
                32,
                32,
                0,
            );
            TRAY_ICON.store(hicon, Ordering::Relaxed);
            TRAY_HWND.store(hwnd, Ordering::Relaxed);
            let data = notify_data(hwnd, hicon);
            Shell_NotifyIconW(NIM_ADD, &data);

            let mut msg = Msg {
                hwnd: 0,
                message: 0,
                wparam: 0,
                lparam: 0,
                time: 0,
                pt: Point { x: 0, y: 0 },
            };
            while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    pub fn sync(listening: bool, playing: bool) {
        let changed = LISTENING.swap(listening, Ordering::Relaxed) != listening
            || PLAYING.swap(playing, Ordering::Relaxed) != playing;
        if changed {
            let hwnd = TRAY_HWND.load(Ordering::Relaxed);
            if hwnd != 0 {
                unsafe {
                    PostMessageW(hwnd, WM_SYNC, 0, 0);
                }
            }
        }
    }

    pub fn shutdown() {
        let hwnd = TRAY_HWND.load(Ordering::Relaxed);
        if hwnd != 0 {
            unsafe {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Event;
    pub fn subscription() -> iced::Subscription<Event> {
        iced::Subscription::none()
    }
    pub fn sync(_listening: bool, _playing: bool) {}
    pub fn shutdown() {}
}

pub use imp::{shutdown, subscription, sync};
