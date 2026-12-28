//! Bloqueio das teclas Windows via hook WH_KEYBOARD_LL em thread dedicada com fila própria.
use coreshift_core::resources::{ResourceError, WindowsKeyBlocker};

#[cfg(windows)]
mod imp {
    use super::*;
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, AtomicU32, Ordering},
            mpsc,
        },
        thread::{self, JoinHandle},
    };

    const WH_KEYBOARD_LL: i32 = 13;
    const WM_KEYDOWN: usize = 0x0100;
    const WM_KEYUP: usize = 0x0101;
    const WM_SYSKEYDOWN: usize = 0x0104;
    const WM_SYSKEYUP: usize = 0x0105;
    const WM_QUIT: u32 = 0x0012;
    const VK_LWIN: u32 = 0x5B;
    const VK_RWIN: u32 = 0x5C;

    #[repr(C)]
    struct KbdLlHookStruct {
        vk_code: u32,
        scan_code: u32,
        flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    struct Msg {
        hwnd: isize,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt_x: i32,
        pt_y: i32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetWindowsHookExW(
            id_hook: i32,
            lpfn: unsafe extern "system" fn(i32, usize, isize) -> isize,
            hmod: isize,
            dw_thread_id: u32,
        ) -> isize;
        fn UnhookWindowsHookEx(hhk: isize) -> i32;
        fn CallNextHookEx(hhk: isize, n_code: i32, wparam: usize, lparam: isize) -> isize;
        fn GetMessageW(lp_msg: *mut Msg, hwnd: isize, min: u32, max: u32) -> i32;
        fn PostThreadMessageW(id_thread: u32, msg: u32, wparam: usize, lparam: isize) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
        fn GetCurrentThread() -> isize;
        fn SetThreadPriority(h_thread: isize, n_priority: i32) -> i32;
    }
    const THREAD_PRIORITY_HIGHEST: i32 = 2;

    unsafe extern "system" fn hook_proc(code: i32, wparam: usize, lparam: isize) -> isize {
        unsafe {
            if code >= 0
                && matches!(wparam, WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP)
                && lparam != 0
            {
                let info = &*(lparam as *const KbdLlHookStruct);
                if info.vk_code == VK_LWIN || info.vk_code == VK_RWIN {
                    return 1;
                }
            }
            CallNextHookEx(0, code, wparam, lparam)
        }
    }

    pub struct WinKeyBlocker {
        active: Arc<AtomicBool>,
        thread_id: Arc<AtomicU32>,
        worker: Option<JoinHandle<()>>,
    }

    impl Default for WinKeyBlocker {
        fn default() -> Self {
            Self {
                active: Arc::new(AtomicBool::new(false)),
                thread_id: Arc::new(AtomicU32::new(0)),
                worker: None,
            }
        }
    }

    impl Drop for WinKeyBlocker {
        fn drop(&mut self) {
            let _ = self.set_blocked(false);
        }
    }

    impl WindowsKeyBlocker for WinKeyBlocker {
        fn is_blocked(&self) -> bool {
            self.active.load(Ordering::Acquire)
        }

        fn set_blocked(&mut self, blocked: bool) -> Result<(), ResourceError> {
            if blocked == self.is_blocked() {
                return Ok(());
            }
            if blocked {
                let (tx, rx) = mpsc::channel();
                let active = Arc::clone(&self.active);
                let tid_slot = Arc::clone(&self.thread_id);
                let handle = thread::Builder::new()
                    .name("coreshift-kbd-hook".into())
                    .spawn(move || unsafe {
                        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
                        let tid = GetCurrentThreadId();
                        let hhk = SetWindowsHookExW(WH_KEYBOARD_LL, hook_proc, 0, 0);
                        if hhk == 0 {
                            let _ = tx.send(Err(ResourceError::Failed(
                                "SetWindowsHookExW falhou".into(),
                            )));
                            return;
                        }
                        tid_slot.store(tid, Ordering::Release);
                        active.store(true, Ordering::Release);
                        let _ = tx.send(Ok(()));
                        let mut msg: Msg = std::mem::zeroed();
                        while GetMessageW(&mut msg, 0, 0, 0) > 0 {}
                        UnhookWindowsHookEx(hhk);
                        active.store(false, Ordering::Release);
                        tid_slot.store(0, Ordering::Release);
                    })
                    .map_err(|e| ResourceError::Failed(e.to_string()))?;
                match rx.recv() {
                    Ok(Ok(())) => {
                        self.worker = Some(handle);
                        Ok(())
                    }
                    Ok(Err(e)) => {
                        let _ = handle.join();
                        Err(e)
                    }
                    Err(_) => Err(ResourceError::Failed("thread do hook encerrou".into())),
                }
            } else {
                let tid = self.thread_id.load(Ordering::Acquire);
                if tid != 0 {
                    unsafe {
                        PostThreadMessageW(tid, WM_QUIT, 0, 0);
                    }
                }
                if let Some(handle) = self.worker.take() {
                    let _ = handle.join();
                }
                self.active.store(false, Ordering::Release);
                Ok(())
            }
        }
    }
}

#[cfg(windows)]
pub use imp::WinKeyBlocker;
