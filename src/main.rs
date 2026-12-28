#![windows_subsystem = "windows"]

mod engine;
mod extensions;
mod resident;
mod shield;
mod store;

use engine::{Browser, Event};
use std::{cell::RefCell, collections::VecDeque, fs, path::PathBuf};
use windows::{
    core::{w, Result, HSTRING},
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{Com::*, LibraryLoader::GetModuleHandleW},
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
};

const DISPATCH: u32 = WM_APP + 1;
thread_local! {
    static EVENTS:RefCell<VecDeque<Event>>=const {RefCell::new(VecDeque::new())};
}

// Run COM callbacks and window changes serially outside the native callback stack.
fn enqueue(hwnd: HWND, event: Event) {
    EVENTS.with(|q| q.borrow_mut().push_back(event));
    unsafe {
        let _ = PostMessageW(Some(hwnd), DISPATCH, WPARAM(0), LPARAM(0));
    }
}

unsafe extern "system" fn window(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_NCCALCSIZE if w.0 != 0 => {
            if GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_POPUP.0 != 0 {
                return LRESULT(0);
            }
            let rect = l.0 as *mut RECT;
            let top = (*rect).top;
            DefWindowProcW(hwnd, msg, w, l);
            let dpi = GetDpiForWindow(hwnd);
            (*rect).top = top
                + if IsZoomed(hwnd).as_bool() {
                    GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi)
                        + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
                } else {
                    1
                };
            return LRESULT(0);
        }
        WM_GETMINMAXINFO => {
            let dpi = GetDpiForWindow(hwnd).max(96) as i32;
            (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                x: 780 * dpi / 96,
                y: 550 * dpi / 96,
            };
            return LRESULT(0);
        }
        WM_DPICHANGED => {
            let r = *(l.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                None,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            return LRESULT(0);
        }
        WM_SIZE => enqueue(hwnd, Event::Resize),
        WM_MOVE => enqueue(hwnd, Event::Move),
        WM_TIMER => enqueue(hwnd, Event::Tick),
        WM_DESTROY => {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, w, l)
}

fn profile() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("MonoBrowser")
}

unsafe fn run() -> Result<()> {
    let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    let instance = HINSTANCE(GetModuleHandleW(None)?.0);
    let class = WNDCLASSW {
        hInstance: instance,
        lpszClassName: w!("MonoBrowserWindow"),
        lpfnWndProc: Some(window),
        hCursor: LoadCursorW(None, IDC_ARROW)?,
        hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
        hIcon: LoadIconW(Some(instance), windows::core::PCWSTR(1 as *const u16))
            .unwrap_or_default(),
        ..Default::default()
    };
    RegisterClassW(&class);
    let dpi = GetDpiForSystem() as i32;
    let sw = GetSystemMetrics(SM_CXSCREEN);
    let sh = GetSystemMetrics(SM_CYSCREEN);
    let width = (1360 * dpi / 96).min(sw - 44);
    let height = (860 * dpi / 96).min(sh - 100);
    let private = std::env::args_os().skip(1).any(|arg| arg == "--private");
    let hwnd = CreateWindowExW(
        Default::default(),
        class.lpszClassName,
        if private {
            w!("Mono · Инкогнито")
        } else {
            w!("Mono")
        },
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
        (sw - width) / 2,
        (sh - height) / 2 - 20,
        width,
        height,
        None,
        None,
        Some(instance),
        None,
    )?;
    let dark = 1i32;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        (&dark as *const i32).cast(),
        4,
    );
    SetWindowPos(
        hwnd,
        None,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
    )?;
    let folder = profile();
    fs::create_dir_all(&folder)?;
    let mut browser = Browser::start(hwnd, folder, private)?;
    let _ = ShowWindow(hwnd, SW_SHOW);
    SetTimer(Some(hwnd), 1, 2000, None);
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
        if msg.message == DISPATCH && msg.hwnd == hwnd {
            let next = EVENTS.with(|q| q.borrow_mut().pop_front());
            if let Some(event) = next {
                if let Err(err) = browser.handle(event) {
                    browser.report(&err);
                }
            }
        } else {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    drop(browser);
    #[cfg(feature = "distribution")]
    if !private {
        // Only installed copies have the updater. Read preferences after the last save.
        {
            let data =
                fs::read(profile().join("preferences.json")).unwrap_or_else(|_| b"{}".to_vec());
            if let Ok(prefs) = serde_json::from_slice::<serde_json::Value>(&data) {
                if prefs["autoUpdate"] != false {
                    if let Ok(exe) = std::env::current_exe() {
                        let mut cmd =
                            std::process::Command::new(exe.with_file_name("MonoUpdate.exe"));
                        if let Some(url) = prefs["updateUrl"].as_str().filter(|v| !v.is_empty()) {
                            cmd.arg(url);
                        }
                        let _ = cmd.spawn();
                    }
                }
            }
        }
    }
    CoUninitialize();
    Ok(())
}
fn main() {
    unsafe {
        if let Err(err) = run() {
            MessageBoxW(
                None,
                &HSTRING::from(format!(
                    "Не удалось запустить Mono. Проверьте наличие WebView2.\n{err}"
                )),
                w!("Mono"),
                MB_ICONERROR,
            );
        }
    }
}
