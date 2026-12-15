use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Arc;

use eframe::egui;
use tokio::sync::mpsc::UnboundedSender;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::models::EngineCommand;

pub const TRAY_ICON_SIZE: u32 = 32;

#[cfg(target_os = "windows")]
mod win32 {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    pub const SW_HIDE: i32 = 0;
    pub const SW_SHOW: i32 = 5;
    pub const SW_RESTORE: i32 = 9;
    pub const WM_CLOSE: u32 = 0x0010;
    const GW_OWNER: u32 = 4;

    #[link(name = "user32")]
    extern "system" {
        fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
        fn SetForegroundWindow(hwnd: isize) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
        fn FindWindowW(class_name: *const u16, window_name: *const u16) -> isize;
        fn GetActiveWindow() -> isize;
        fn GetWindowThreadProcessId(hwnd: isize, process_id: *mut u32) -> u32;
        fn EnumWindows(
            enum_func: unsafe extern "system" fn(isize, isize) -> i32,
            lparam: isize,
        ) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn GetWindow(hwnd: isize, cmd: u32) -> isize;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcessId() -> u32;
    }

    fn window_pid(hwnd: isize) -> u32 {
        let mut pid: u32 = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
        }
        pid
    }

    struct EnumState {
        target_pid: u32,
        visible_hwnd: isize,
        any_hwnd: isize,
    }

    unsafe extern "system" fn enum_windows_proc(hwnd: isize, lparam: isize) -> i32 {
        let state = &mut *(lparam as *mut EnumState);
        if window_pid(hwnd) == state.target_pid && GetWindow(hwnd, GW_OWNER) == 0 {
            if state.any_hwnd == 0 {
                state.any_hwnd = hwnd;
            }
            if IsWindowVisible(hwnd) != 0 {
                state.visible_hwnd = hwnd;
                return 0; // stop enumeration once we find the visible top-level window
            }
        }
        1
    }

    pub fn resolve_main_hwnd() -> isize {
        let current_pid = unsafe { GetCurrentProcessId() };

        // 1. Exact title match via FindWindowW, verified against current process ID.
        let wide_title: Vec<u16> = OsStr::new(crate::app_settings::WINDOW_CONFIG.title)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let found = unsafe { FindWindowW(std::ptr::null(), wide_title.as_ptr()) };
        if found != 0 && window_pid(found) == current_pid {
            return found;
        }

        // 2. Active window on the current thread (valid during UI interactions).
        let active = unsafe { GetActiveWindow() };
        if active != 0 && window_pid(active) == current_pid {
            return active;
        }

        // 3. Fallback: enumerate top-level unowned windows belonging to this process.
        let mut state = EnumState {
            target_pid: current_pid,
            visible_hwnd: 0,
            any_hwnd: 0,
        };
        unsafe {
            EnumWindows(enum_windows_proc, &mut state as *mut EnumState as isize);
        }
        if state.visible_hwnd != 0 {
            state.visible_hwnd
        } else {
            state.any_hwnd
        }
    }

    pub fn show_and_focus(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
        }
    }

    pub fn hide(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        unsafe {
            ShowWindow(hwnd, SW_HIDE);
        }
    }

    pub fn show_and_close(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
    }
}

/// Resolve the native main window handle (`HWND` on Windows, `0` on other platforms).
pub fn resolve_main_hwnd() -> isize {
    #[cfg(target_os = "windows")]
    {
        win32::resolve_main_hwnd()
    }
    #[cfg(not(target_os = "windows"))]
    {
        0
    }
}

/// Ensure `main_hwnd` holds a valid native handle, resolving it lazily if not yet cached.
pub fn ensure_main_hwnd(main_hwnd: &Arc<AtomicIsize>) -> isize {
    let cached = main_hwnd.load(Ordering::SeqCst);
    if cached != 0 {
        return cached;
    }
    let resolved = resolve_main_hwnd();
    if resolved != 0 {
        main_hwnd.store(resolved, Ordering::SeqCst);
    }
    resolved
}

/// Holds the active OS system tray icon handle.
/// Dropping this struct removes the icon from the Windows notification area.
pub struct SystemTray {
    _tray_icon: TrayIcon,
}

/// Restore and focus the main application window from a hidden/minimized tray state.
/// Safe to call from any thread (including the background tray event listener thread).
pub fn restore_window(
    ctx: &egui::Context,
    window_hidden: &Arc<AtomicBool>,
    main_hwnd: &Arc<AtomicIsize>,
) {
    window_hidden.store(false, Ordering::SeqCst);
    #[cfg(target_os = "windows")]
    {
        let hwnd = ensure_main_hwnd(main_hwnd);
        win32::show_and_focus(hwnd);
    }
    #[cfg(not(target_os = "windows"))]
    let _ = main_hwnd;

    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    ctx.request_repaint();
}

/// Hide the main application window to the Windows system tray so eframe stops rendering
/// (0% CPU/GPU for UI while background automation continues).
pub fn hide_window_to_tray(
    ctx: &egui::Context,
    window_hidden: &Arc<AtomicBool>,
    main_hwnd: &Arc<AtomicIsize>,
) {
    #[cfg(target_os = "windows")]
    let hwnd = ensure_main_hwnd(main_hwnd);
    #[cfg(not(target_os = "windows"))]
    let _ = main_hwnd;

    window_hidden.store(true, Ordering::SeqCst);
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));

    #[cfg(target_os = "windows")]
    win32::hide(hwnd);
}

/// Generate a 32x32 RGBA tray icon programmatically:
/// dark rounded square (`#1E1E1E`) with subtle border (`#383838`) and YouTube red (`#F44336`)
/// centered play triangle. No external `.ico` file dependency required.
pub fn generate_tray_icon_rgba() -> Vec<u8> {
    let size = TRAY_ICON_SIZE as usize;
    let mut rgba = vec![0u8; size * size * 4];

    let center = (size as f32 - 1.0) / 2.0;
    let half = 14.5_f32;
    let corner_r = 6.0_f32;

    // Play triangle vertices (pointing right, optically centered)
    let ax = 11.5_f32;
    let ay = 8.5_f32;
    let bx = 11.5_f32;
    let by = 23.5_f32;
    let cx = 23.5_f32;
    let cy = 16.0_f32;

    for y in 0..size {
        for x in 0..size {
            let px = x as f32;
            let py = y as f32;

            // Signed distance to rounded rectangle
            let dx = (px - center).abs() - (half - corner_r);
            let dy = (py - center).abs() - (half - corner_r);
            let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - corner_r;

            let idx = (y * size + x) * 4;
            if dist > 0.5 {
                // Transparent outside rounded square
                continue;
            }

            let alpha = ((0.5 - dist).clamp(0.0, 1.0) * 255.0).round() as u8;

            if point_in_triangle(px, py, ax, ay, bx, by, cx, cy) {
                // YouTube red (#F44336)
                rgba[idx] = 0xF4;
                rgba[idx + 1] = 0x43;
                rgba[idx + 2] = 0x36;
                rgba[idx + 3] = 0xFF;
            } else if dist > -1.2 {
                // Subtle border (#383838)
                rgba[idx] = 0x38;
                rgba[idx + 1] = 0x38;
                rgba[idx + 2] = 0x38;
                rgba[idx + 3] = alpha;
            } else {
                // Dark Material surface (#1E1E1E)
                rgba[idx] = 0x1E;
                rgba[idx + 1] = 0x1E;
                rgba[idx + 2] = 0x1E;
                rgba[idx + 3] = alpha;
            }
        }
    }

    rgba
}

fn point_in_triangle(
    px: f32,
    py: f32,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    cx: f32,
    cy: f32,
) -> bool {
    let d1 = (px - bx) * (ay - by) - (ax - bx) * (py - by);
    let d2 = (px - cx) * (by - cy) - (bx - cx) * (py - cy);
    let d3 = (px - ax) * (cy - ay) - (cx - ax) * (py - ay);

    let has_neg = (d1 < 0.0) || (d2 < 0.0) || (d3 < 0.0);
    let has_pos = (d1 > 0.0) || (d2 > 0.0) || (d3 > 0.0);
    !(has_neg && has_pos)
}

impl SystemTray {
    /// Initialize the Windows system tray icon, context menu, and zero-CPU background
    /// listener threads so clicking the tray icon or menu items wakes a hidden eframe window.
    pub fn init(
        ctx: egui::Context,
        cmd_tx: UnboundedSender<EngineCommand>,
        window_hidden: Arc<AtomicBool>,
        force_exit: Arc<AtomicBool>,
        main_hwnd: Arc<AtomicIsize>,
    ) -> Result<Self, String> {
        let rgba = generate_tray_icon_rgba();
        let icon = Icon::from_rgba(rgba, TRAY_ICON_SIZE, TRAY_ICON_SIZE)
            .map_err(|e| format!("Không thể tạo biểu tượng System Tray: {e}"))?;

        let open_item = MenuItem::new("Mở Auto YouTube Studio", true, None);
        let pause_item = MenuItem::new("Tạm dừng Automation", true, None);
        let exit_item = MenuItem::new("Thoát hoàn toàn", true, None);

        let open_id = open_item.id().clone();
        let pause_id = pause_item.id().clone();
        let exit_id = exit_item.id().clone();

        let menu = Menu::new();
        menu.append(&open_item)
            .map_err(|e| format!("Lỗi thêm menu tray (Mở): {e}"))?;
        menu.append(&pause_item)
            .map_err(|e| format!("Lỗi thêm menu tray (Tạm dừng): {e}"))?;
        menu.append(&PredefinedMenuItem::separator())
            .map_err(|e| format!("Lỗi thêm separator menu tray: {e}"))?;
        menu.append(&exit_item)
            .map_err(|e| format!("Lỗi thêm menu tray (Thoát): {e}"))?;

        let tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip("Auto YouTube Studio")
            .with_icon(icon)
            .build()
            .map_err(|e| format!("Không thể khởi tạo System Tray: {e}"))?;

        // Background thread 1: blocking recv() on TrayIconEvent (0% CPU while idle).
        // Required on Windows because eframe::App::update stops running while Visible(false).
        {
            let ctx = ctx.clone();
            let window_hidden = Arc::clone(&window_hidden);
            let main_hwnd = Arc::clone(&main_hwnd);
            let _ = std::thread::Builder::new()
                .name("tray-icon-events".to_string())
                .spawn(move || {
                    let receiver = TrayIconEvent::receiver();
                    while let Ok(event) = receiver.recv() {
                        match event {
                            TrayIconEvent::Click {
                                button: MouseButton::Left,
                                button_state: MouseButtonState::Up,
                                ..
                            }
                            | TrayIconEvent::DoubleClick {
                                button: MouseButton::Left,
                                ..
                            } => {
                                restore_window(&ctx, &window_hidden, &main_hwnd);
                            }
                            _ => {}
                        }
                    }
                });
        }

        // Background thread 2: blocking recv() on MenuEvent (0% CPU while idle).
        {
            let _ = std::thread::Builder::new()
                .name("tray-menu-events".to_string())
                .spawn(move || {
                    let receiver = MenuEvent::receiver();
                    while let Ok(event) = receiver.recv() {
                        if event.id == open_id {
                            restore_window(&ctx, &window_hidden, &main_hwnd);
                        } else if event.id == pause_id {
                            let _ = cmd_tx.send(EngineCommand::PauseAutomation);
                        } else if event.id == exit_id {
                            force_exit.store(true, Ordering::SeqCst);
                            window_hidden.store(false, Ordering::SeqCst);
                            #[cfg(target_os = "windows")]
                            {
                                let hwnd = ensure_main_hwnd(&main_hwnd);
                                win32::show_and_close(hwnd);
                            }
                            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            ctx.request_repaint();
                        }
                    }
                });
        }

        Ok(Self {
            _tray_icon: tray_icon,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_icon_rgba_has_expected_dimensions_and_colors() {
        let rgba = generate_tray_icon_rgba();
        assert_eq!(rgba.len(), (TRAY_ICON_SIZE * TRAY_ICON_SIZE * 4) as usize);

        // Top-left corner (0, 0) must be transparent due to rounded square
        assert_eq!(rgba[3], 0);

        // Center pixel (16, 16) lies inside the YouTube red play triangle
        let center_idx = (16 * TRAY_ICON_SIZE as usize + 16) * 4;
        assert_eq!(rgba[center_idx], 0xF4);
        assert_eq!(rgba[center_idx + 1], 0x43);
        assert_eq!(rgba[center_idx + 2], 0x36);
        assert_eq!(rgba[center_idx + 3], 0xFF);

        // Icon::from_rgba accepts our generated buffer
        assert!(Icon::from_rgba(rgba, TRAY_ICON_SIZE, TRAY_ICON_SIZE).is_ok());
    }
}
