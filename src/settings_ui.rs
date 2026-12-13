//! Curosu 设置窗口，布局与控件参考 osu!lazer。
//! 直接读写共享 Settings，变更时保存并通知覆盖层线程重新应用。

mod app_rules;
mod controls;
mod layout;
mod medals;
mod profile;

use crate::log::log;
use crate::overlay::{window_executable_name, Medal, Medals, MSG_SETTINGS_CHANGED};
use crate::settings::{AnimationStyle, AppCursorRule, Settings};
use controls::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, EnumWindows, FindWindowW, GetWindowRect, GetWindowTextW, IsWindowVisible,
    PostMessageW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow, GWLP_WNDPROC, HTBOTTOM,
    HTBOTTOMLEFT, HTBOTTOMRIGHT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, SW_HIDE,
    SW_RESTORE, SW_SHOWMINNOACTIVE, WM_NCHITTEST, WNDPROC,
};

const APP_ICON_ICO: &[u8] = include_bytes!("../assets/icon.ico");
const TORUS_REGULAR_OTF: &[u8] = include_bytes!("../assets/Torus-Regular.otf");

/// 使用内嵌 Torus 作为拉丁文字体，并以系统微软雅黑补齐中文字符。
fn setup_fonts(ctx: &egui::Context) {
    let yahei_candidates = [
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\msyh.ttf",
        r"C:\Windows\Fonts\msyhbd.ttc",
    ];

    let mut fonts = egui::FontDefinitions::default();
    let mut has_yahei = false;
    fonts.font_data.insert(
        "torus".to_owned(),
        egui::FontData::from_static(TORUS_REGULAR_OTF),
    );
    for path in yahei_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("msyh".to_owned(), egui::FontData::from_owned(bytes));
            has_yahei = true;
            break;
        }
    }

    if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        if has_yahei {
            family.insert(0, "msyh".to_owned());
        }
        family.insert(0, "torus".to_owned());
    }
    if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
        if has_yahei {
            family.insert(0, "msyh".to_owned());
        }
        family.insert(0, "torus".to_owned());
    }

    ctx.set_fonts(fonts);
    if has_yahei {
        log("settings_ui: loaded embedded Torus with Microsoft YaHei fallback");
    } else {
        log("settings_ui: loaded embedded Torus; Microsoft YaHei fallback unavailable");
    }
}

/// eframe 默认会显示一个白色的 e。ICO 中的第一项是 PNG，直接解码后
/// 传给 viewport，设置窗口、任务栏和 Alt-Tab 会使用 Curosu 图标。
fn load_app_icon() -> Option<egui::IconData> {
    if APP_ICON_ICO.len() < 22 {
        return None;
    }
    let image_size = u32::from_le_bytes(APP_ICON_ICO[14..18].try_into().ok()?) as usize;
    let image_offset = u32::from_le_bytes(APP_ICON_ICO[18..22].try_into().ok()?) as usize;
    let image_end = image_offset.checked_add(image_size)?;
    let png_bytes = APP_ICON_ICO.get(image_offset..image_end)?;

    let mut decoder = png::Decoder::new(png_bytes);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut rgba = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut rgba).ok()?;
    if info.color_type != png::ColorType::Rgba {
        return None;
    }
    rgba.truncate((info.width as usize) * (info.height as usize) * 4);
    Some(egui::IconData {
        rgba,
        width: info.width,
        height: info.height,
    })
}

/// 设置线程的控制命令。
pub enum UiCmd {
    /// 显示并聚焦设置窗口（窗口未创建时由 egui 命令兜底）。
    Show,
    /// 请求关闭设置线程（程序退出时）。
    Quit,
}

/// 设置窗口自身的 HWND（首帧由设置线程记录，overlay 用它控制显示/隐藏）。
/// 用原生 ShowWindow 控制显示比 egui 的 ViewportCommand::Visible 更可靠，
/// 避免隐藏后事件循环不再处理命令导致"关了就打不开"。
static SETTINGS_HWND: AtomicUsize = AtomicUsize::new(0);

/// winit 0.29 无装饰窗口不处理 WM_NCHITTEST，全窗口都是客户区，
/// 边缘拖拽无法缩放。子类化窗口过程，在 8 物理像素边缘返回缩放命中码。
static PREV_WNDPROC: AtomicUsize = AtomicUsize::new(0);
/// 缩放热区宽度（物理像素，接近系统默认边框 4+4）。
const RESIZE_BORDER_PX: i32 = 8;

unsafe extern "system" fn settings_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCHITTEST {
        // lparam 为屏幕物理坐标（两个有符号 16 位）
        let x = (lparam as u16) as i16 as i32;
        let y = ((lparam as usize) >> 16) as u16 as i16 as i32;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(hwnd, &mut rect) != 0 {
            let left = x - rect.left;
            let right = rect.right - x;
            let top = y - rect.top;
            let bottom = rect.bottom - y;
            let hit = if top < RESIZE_BORDER_PX {
                if left < RESIZE_BORDER_PX {
                    HTTOPLEFT
                } else if right < RESIZE_BORDER_PX {
                    HTTOPRIGHT
                } else {
                    HTTOP
                }
            } else if bottom < RESIZE_BORDER_PX {
                if left < RESIZE_BORDER_PX {
                    HTBOTTOMLEFT
                } else if right < RESIZE_BORDER_PX {
                    HTBOTTOMRIGHT
                } else {
                    HTBOTTOM
                }
            } else if left < RESIZE_BORDER_PX {
                HTLEFT
            } else if right < RESIZE_BORDER_PX {
                HTRIGHT
            } else {
                0
            };
            if hit != 0 {
                return hit as LRESULT;
            }
        }
    }
    let prev = PREV_WNDPROC.load(Ordering::SeqCst);
    let prev_proc: WNDPROC = Some(std::mem::transmute(prev));
    CallWindowProcW(prev_proc, hwnd, msg, wparam, lparam)
}

/// 子类化（在 winit 事件循环线程内调用，同线程安全）。
unsafe fn install_resize_subclass(hwnd: HWND) {
    let old = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, settings_wndproc as *const () as isize);
    if old != 0 {
        PREV_WNDPROC.store(old as usize, Ordering::SeqCst);
    } else {
        log("settings_ui: resize subclass failed");
    }
}

/// Windows 11+ DWM 圆角；Windows 10 不支持该属性，失败静默忽略（保持方角）。
unsafe fn apply_win11_rounded_corners(hwnd: HWND) {
    let preference: i32 = DWMWCP_ROUND;
    let hr = DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE as u32,
        &preference as *const i32 as *const core::ffi::c_void,
        std::mem::size_of::<i32>() as u32,
    );
    if hr != 0 {
        log("settings_ui: DWM rounded corners unavailable (pre-Win11)");
    }
}

struct SettingsApp {
    view: layout::View,
    settings: Arc<Mutex<Settings>>,
    hwnd: HWND,
    rx: Receiver<UiCmd>,
    settings_hwnd_found: bool,
    selectable_windows: Vec<WindowChoice>,
    selected_window_executable: Option<String>,
    selected_rule: Option<AppCursorRule>,
}

#[derive(Clone)]
struct WindowChoice {
    executable: String,
    label: String,
}

impl SettingsApp {
    fn refresh_selectable_windows(&mut self) {
        self.selectable_windows = enumerate_visible_windows();
        if let Some(selected) = &self.selected_window_executable {
            if !self
                .selectable_windows
                .iter()
                .any(|window| &window.executable == selected)
            {
                self.selected_window_executable = None;
                self.selected_rule = None;
            }
        }
    }

    /// 记录设置窗口自己的 HWND，供 overlay 原生显示/隐藏。
    fn find_own_hwnd(&mut self) {
        if self.settings_hwnd_found {
            return;
        }
        let title: Vec<u16> = "Curosu 设置\0".encode_utf16().collect();
        unsafe {
            let w = FindWindowW(std::ptr::null(), title.as_ptr());
            if !w.is_null() {
                SETTINGS_HWND.store(w as usize, Ordering::SeqCst);
                self.settings_hwnd_found = true;
                apply_win11_rounded_corners(w);
                install_resize_subclass(w);
            }
        }
    }

    /// 处理控制命令；把"关闭"拦截为"隐藏"，窗口常驻可再次打开。
    fn handle_commands(&mut self, ctx: &egui::Context) {
        self.find_own_hwnd();

        while let Ok(cmd) = self.rx.try_recv() {
            match cmd {
                UiCmd::Show => {
                    let h = SETTINGS_HWND.load(Ordering::SeqCst);
                    if h != 0 {
                        unsafe {
                            ShowWindow(h as HWND, SW_RESTORE);
                            SetForegroundWindow(h as HWND);
                        }
                    } else {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                }
                UiCmd::Quit => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        // 用户点关闭按钮：不销毁窗口/不退出事件循环，改为隐藏，可再次打开。
        if ctx.input(|i| i.viewport().close_requested()) {
            self.view.shelf.cancel_flashlight();
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            let h = SETTINGS_HWND.load(Ordering::SeqCst);
            if h != 0 {
                unsafe {
                    // eframe 0.28 会反复请求隐藏窗口无法收到的重绘消息。
                    // 先最小化，让事件循环撤销待处理的重绘，再从任务栏隐藏。
                    ShowWindow(h as HWND, SW_SHOWMINNOACTIVE);
                    ShowWindow(h as HWND, SW_HIDE);
                }
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            }
        }
        // 可见时刷新时长、统计和成就。托盘使用 SW_RESTORE 原生唤醒窗口。
        let h = SETTINGS_HWND.load(Ordering::SeqCst) as HWND;
        if h.is_null() || unsafe { IsWindowVisible(h) } != 0 {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }
}

impl eframe::App for SettingsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_commands(ctx);

        let mut s = {
            let g = self.settings.lock().unwrap_or_else(|e| e.into_inner());
            g.clone()
        };
        let before = s.clone();

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG))
            .show(ctx, |ui| self.draw_settings(ui, &mut s, Medals::current()));
        if std::mem::take(&mut self.view.wysi_requested) {
            unsafe {
                PostMessageW(self.hwnd, crate::overlay::MSG_WYSI, 0, 0);
            }
        }
        if let Some(action) = self.view.shelf.action.take() {
            let (message, medal) = match action {
                medals::Action::Replay(medal) => (crate::overlay::MSG_REPLAY_MEDAL, medal),
                medals::Action::Fling(medal) => (crate::overlay::MSG_FLING_MEDAL, medal),
                medals::Action::Unlock(medal) => (crate::overlay::MSG_SHELF_AWARD, medal),
            };
            unsafe {
                PostMessageW(self.hwnd, message, medal as WPARAM, 0);
            }
            ctx.request_repaint();
        }

        if s != before {
            s.save();
            {
                let mut g = self.settings.lock().unwrap_or_else(|e| e.into_inner());
                *g = s;
            }
            unsafe {
                PostMessageW(self.hwnd, MSG_SETTINGS_CHANGED, 0, 0);
            }
        }
    }
}

fn enumerate_visible_windows() -> Vec<WindowChoice> {
    let mut windows: Vec<WindowChoice> = Vec::new();
    unsafe {
        EnumWindows(
            Some(collect_visible_window),
            &mut windows as *mut Vec<WindowChoice> as LPARAM,
        );
    }
    windows.sort_by(|left, right| left.label.cmp(&right.label));
    windows
}

unsafe extern "system" fn collect_visible_window(hwnd: HWND, lparam: LPARAM) -> i32 {
    if IsWindowVisible(hwnd) == 0 {
        return 1;
    }
    let mut title = [0u16; 256];
    let title_len = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32);
    if title_len <= 0 {
        return 1;
    }
    let Some(executable) = window_executable_name(hwnd) else {
        return 1;
    };
    if executable.eq_ignore_ascii_case("curosu.exe") {
        return 1;
    }

    let windows = &mut *(lparam as *mut Vec<WindowChoice>);
    if windows
        .iter()
        .any(|window| window.executable.eq_ignore_ascii_case(&executable))
    {
        return 1;
    }
    let title = String::from_utf16_lossy(&title[..title_len as usize]);
    windows.push(WindowChoice {
        label: format!("{executable} — {title}"),
        executable,
    });
    1
}

/// 常驻设置线程的命令发送端与启动标记。
/// 设置窗口只在启动时创建一次、run_native 常驻运行；打开/关闭通过命令通道
/// 控制显示/隐藏，窗口从不销毁、事件循环从不退出，彻底避免反复创建/复用
/// winit 事件循环导致的"关闭后打不开 / 关闭卡死"问题。
static CMD_TX: Mutex<Option<Sender<UiCmd>>> = Mutex::new(None);
static STARTED: AtomicBool = AtomicBool::new(false);

/// 幂等地启动常驻设置线程（窗口初始隐藏，收到 Show 后显示）。
pub fn ensure_started(settings: Arc<Mutex<Settings>>, hwnd: HWND) {
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let hwnd_usize = hwnd as usize; // HWND 非 Send，跨线程用 usize 传递
    let (tx, rx) = channel();
    *CMD_TX.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
    std::thread::spawn(move || settings_thread(rx, settings, hwnd_usize));
}

/// 显示设置窗口（幂等）。原生 ShowWindow 优先，可靠且不依赖事件循环唤醒。
pub fn show() {
    let h = SETTINGS_HWND.load(Ordering::SeqCst);
    if h != 0 {
        unsafe {
            ShowWindow(h as HWND, SW_RESTORE);
            SetForegroundWindow(h as HWND);
        }
        return;
    }
    // 首次：窗口尚未创建（设置线程刚启动），发命令由设置线程显示。
    if let Some(tx) = CMD_TX.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        let _ = tx.send(UiCmd::Show);
    }
}

/// 请求关闭设置线程（overlay 退出时调用）。
pub fn quit() {
    if let Some(tx) = CMD_TX.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        let _ = tx.send(UiCmd::Quit);
    }
}

/// 常驻设置线程：创建窗口后 run_native 阻塞运行事件循环，
/// 通过命令通道控制显示/隐藏。
fn settings_thread(rx: Receiver<UiCmd>, settings: Arc<Mutex<Settings>>, hwnd_usize: usize) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let native_options = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([570.0, 780.0])
                .with_title("Curosu 设置")
                // 隐藏系统标题栏，改由顶部自绘标题栏接管（拖动/最小化/关闭）。
                .with_decorations(false)
                // 无装饰窗口仍可拖拽边缘缩放：winit 保留 WS_SIZEBOX 缩放边框，
                // 仅通过 WM_NCCALCSIZE 抹掉可见边框。
                .with_resizable(true)
                .with_min_inner_size([380.0, 480.0])
                .with_minimize_button(true)
                .with_maximize_button(false)
                // 初始隐藏，由 open_settings 发送 Show 后再显示。
                .with_visible(false),
            // 主线程已被覆盖层消息循环占用；winit 默认拒绝在
            // 非主线程创建事件循环，需显式 any_thread。
            event_loop_builder: Some(Box::new(|builder| {
                #[cfg(windows)]
                {
                    use winit::platform::windows::EventLoopBuilderExtWindows;
                    builder.with_any_thread(true);
                }
                let _ = builder;
            })),
            ..Default::default()
        };
        let mut native_options = native_options;
        if let Some(icon) = load_app_icon() {
            native_options.viewport = native_options.viewport.with_icon(icon);
        }
        let app_creator = move |cc: &eframe::CreationContext<'_>| {
            setup_fonts(&cc.egui_ctx);
            setup_style(&cc.egui_ctx);
            Ok(Box::new(SettingsApp {
                view: layout::View::default(),
                settings: settings.clone(),
                hwnd: hwnd_usize as HWND,
                rx,
                settings_hwnd_found: false,
                selectable_windows: Vec::new(),
                selected_window_executable: None,
                selected_rule: None,
            }) as Box<dyn eframe::App>)
        };
        match eframe::run_native("Curosu", native_options, Box::new(app_creator)) {
            Err(e) => log(&format!("settings_ui: run_native error: {e:?}")),
            Ok(()) => {}
        }
    }));
    if let Err(e) = result {
        log(&format!("settings_ui: eframe thread panicked: {e:?}"));
    }
    log("settings_ui: settings thread exited");
}

#[test]
fn app_rule_picker_walkthrough() {
    use crate::settings::{AppProfile, ClickEffect, MAX_TRAIL_LENGTH, MAX_TRAIL_WIDTH};
    use egui::{pos2, vec2, Event, PointerButton, Pos2, RawInput, Rect};
    // 扣除侧栏，分别模拟最小窗口和默认窗口中的可用宽度。
    for width in [320.0, 400.0] {
        let ctx = egui::Context::default();
        setup_fonts(&ctx);
        setup_style(&ctx);
        let (_, rx) = channel();
        let mut settings = Settings::default();
        let mut app = SettingsApp {
            view: layout::View::default(),
            settings: Arc::new(Mutex::new(Settings::default())),
            hwnd: std::ptr::null_mut(),
            rx,
            settings_hwnd_found: true,
            selectable_windows: vec![WindowChoice {
                executable: "Heroes3.exe".to_owned(),
                label: format!(
                    "Heroes3.exe — 英雄无敌 III {}",
                    "extended window title ".repeat(5)
                ),
            }],
            selected_window_executable: None,
            selected_rule: None,
        };
        let mut draw = |events: Vec<Event>| {
            let output = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width + 56.0, 1400.0))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::none())
                        .show(ctx, |ui| {
                            ui.allocate_ui_with_layout(
                                vec2(width, 400.0),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    app.add_rule_section(ui, &mut settings);
                                    app.rule_list_section(ui, &mut settings, "");
                                    assert!(
                                        ui.min_rect().width() <= width + 1.0,
                                        "Unexpected width {} (max {})",
                                        ui.min_rect().width(),
                                        width
                                    );
                                },
                            );
                        });
                },
            );
            output
                .shapes
                .into_iter()
                .filter_map(|c| {
                    if let egui::Shape::Text(t) = c.shape {
                        Some((
                            t.galley.text().to_owned(),
                            t.pos + vec2(6.0, t.galley.size().y / 2.0),
                        ))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        };
        let mut click_on = |label: &str| {
            // 等弹出菜单完成布局，通过绘制出的文字定位选项，避免绑定固定屏幕坐标。
            draw(vec![]);
            let labels = draw(vec![]);
            let mut pos = labels
                .iter()
                .rev()
                .find(|(s, _)| s == label || (label == "Heroes3.exe" && s.starts_with(label)))
                .unwrap_or_else(|| panic!("missing {label} in {labels:?}"))
                .1;
            if matches!(label, "拖尾长度" | "拖尾粗细") {
                // 保留标签的纵坐标，点击该行滑轨右端。
                pos.x = width - 30.0;
            }
            draw(vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                draw(vec![Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Default::default(),
                }]);
            }
            draw(vec![Event::PointerMoved(pos2(3.0, 550.0))]);
        };
        for label in [
            "选择窗口…",
            "Heroes3.exe",
            "选择规则…",
            "始终隐藏",
            "添加规则",
            "始终隐藏",
            "全屏时仍显示",
            "全屏时仍显示",
            "始终隐藏",
            "移除",
            // 不添加显示规则也能独立配置。展开全部拖尾控件后仍能清空。
            "选择窗口…",
            "Heroes3.exe",
            "独立配置",
            "自定义光标大小 · 全局 30 px",
            "常驻拖尾",
            "开启",
            "自定义拖尾长度 · 全局 180 px",
            "自定义拖尾粗细 · 全局 14 px",
            "点击效果",
            "波纹与粒子",
            "收起",
            "配置",
            "全部跟随全局",
            "常驻拖尾",
            "开启",
            "自定义拖尾长度 · 全局 180 px",
            "拖尾长度",
            "自定义拖尾粗细 · 全局 14 px",
            "拖尾粗细",
            "常驻拖尾",
            "关闭",
            "常驻拖尾",
            "开启",
            "点击效果",
            "波纹",
            "收起",
        ] {
            click_on(label);
        }
        assert_eq!(settings.app_rules().count(), 0);
        assert_eq!(
            settings.app_profile("HEROES3.EXE"),
            AppProfile {
                cursor_trail: Some(true),
                trail_length: Some(MAX_TRAIL_LENGTH),
                trail_width: Some(MAX_TRAIL_WIDTH),
                click_effect: Some(ClickEffect::Ripple),
                ..Default::default()
            }
        );
        assert!(!settings.cursor_trail);
        assert_eq!(settings.trail_length, 180.0);
        assert_eq!(settings.trail_width, 14.0);
        assert_eq!(settings.click_effect, ClickEffect::Off);
    }
}
