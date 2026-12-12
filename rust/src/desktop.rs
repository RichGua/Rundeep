//! HWNDs and GDI resources stay on this thread. The window proc forwards work
//! to the queue, never borrows App across re-entrant Win32 calls.
use rundeep::{Answer, Control, Mode, Session, Stage};
use std::{
    mem::zeroed,
    path::PathBuf,
    ptr::{null, null_mut},
    thread::{self, JoinHandle},
    time::Instant,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, LibraryLoader::*},
        UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};

const BRAND: i32 = 10;
const SUBTITLE: i32 = 11;
const MODE: i32 = 20;
const DIR: i32 = 30;
const PICK: i32 = 31;
const STATUS: i32 = 40;
const OUTPUT: i32 = 41;
const TASK: i32 = 50;
const SEND: i32 = 51;
const CONTINUE: i32 = 52;
const HINT: i32 = 53;
const DO: u32 = WM_APP + 1;
const LAYOUT: u32 = WM_APP + 2;
const CLOSE: u32 = WM_APP + 3;
const READY: u32 = WM_APP + 4;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
unsafe fn set(h: HWND, s: &str) {
    SetWindowTextW(h, wide(s).as_ptr());
}
unsafe fn get(h: HWND) -> String {
    let mut buf = vec![0; GetWindowTextLengthW(h) as usize + 1];
    let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..n as usize])
}
unsafe fn scale(hwnd: HWND, n: i32) -> i32 {
    let d = GetDpiForWindow(hwnd);
    (n * (if d == 0 { 96 } else { d as i32 }) + 48) / 96
}

unsafe extern "system" fn window(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_GETMINMAXINFO => {
            let min = &mut *(l as *mut MINMAXINFO);
            min.ptMinTrackSize = POINT {
                x: scale(h, 676),
                y: scale(h, 538),
            };
        }
        WM_DPICHANGED => {
            let r = *(l as *const RECT);
            SetWindowPos(
                h,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
            PostMessageW(h, LAYOUT, 1, 0);
        }
        WM_SIZE => {
            PostMessageW(h, LAYOUT, 0, 0);
        }
        WM_COMMAND if w >> 16 == BN_CLICKED as usize => {
            PostMessageW(h, DO, w & 0xffff, 0);
        }
        WM_CLOSE => {
            PostMessageW(h, CLOSE, 0, 0);
        }
        WM_DESTROY => PostQuitMessage(0),
        WM_CTLCOLORSTATIC => {
            let dc = w as HDC;
            let which = GetDlgCtrlID(l as HWND);
            SetTextColor(
                dc,
                if which == STATUS {
                    0x61500a
                } else if which == HINT || which == SUBTITLE {
                    0x725e51
                } else {
                    0x30221b
                },
            );
            SetBkColor(dc, GetSysColor(COLOR_WINDOW));
            return GetSysColorBrush(COLOR_WINDOW) as isize;
        }
        READY => {
            let edit = GetDlgItem(h, TASK);
            return (IsWindowVisible(edit) != 0
                && IsWindowEnabled(edit) != 0
                && !GetPropW(h, w!("RunDeep.Painted")).is_null()) as isize;
        }
        _ => return DefWindowProcW(h, msg, w, l),
    }
    0
}

struct Work {
    ctl: Control,
    join: JoinHandle<Result<Answer, &'static str>>,
    start: Instant,
}
struct App {
    h: HWND,
    fonts: [HFONT; 3],
    mode: Mode,
    work: Option<Work>,
    session: Option<Session>,
    closing: bool,
}
impl App {
    unsafe fn at(&self, id: i32) -> HWND {
        GetDlgItem(self.h, id)
    }
    unsafe fn add(&self, id: i32, class: *const u16, title: &str, style: u32) {
        let child = CreateWindowExW(
            0,
            class,
            wide(title).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            1,
            1,
            self.h,
            id as HMENU,
            GetModuleHandleW(null()),
            null(),
        );
        if child.is_null() {
            std::process::exit(3);
        }
    }
    unsafe fn make(&mut self) {
        let edit = WS_BORDER | WS_TABSTOP;
        let multiline = edit | WS_VSCROLL | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32;
        self.add(BRAND, w!("STATIC"), "RunDeep", 0);
        self.add(
            SUBTITLE,
            w!("STATIC"),
            "项目阅读   /   只读请求 · 不自动批准",
            0,
        );
        for (i, m) in Mode::ALL.iter().enumerate() {
            self.add(
                MODE + i as i32,
                w!("BUTTON"),
                m.label(),
                BS_AUTORADIOBUTTON as u32 | if i == 0 { WS_TABSTOP | WS_GROUP } else { 0 },
            );
        }
        SendMessageW(self.at(MODE), BM_SETCHECK, 1, 0);
        self.add(DIR, w!("EDIT"), "", edit | WS_GROUP | ES_AUTOHSCROLL as u32);
        self.add(PICK, w!("BUTTON"), "选项目…", WS_TABSTOP);
        self.add(
            STATUS,
            w!("STATIC"),
            "尚未连接引擎。选择可信项目，输入任务后再发送。",
            0,
        );
        self.add(OUTPUT, w!("EDIT"), "结果将在这里显示。\r\n\r\n先选一个可信项目，在下方输入任务。例如：\r\n找出项目的入口文件，说明启动时有哪些耗时步骤，并列出对应的文件路径。", multiline | ES_READONLY as u32);
        self.add(TASK, w!("EDIT"), "", multiline);
        self.add(
            CONTINUE,
            w!("BUTTON"),
            "继续上次 DSH 会话",
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
        );
        EnableWindow(self.at(CONTINUE), 0);
        self.add(
            HINT,
            w!("STATIC"),
            "Ctrl + Enter 发送  ·  使用官方 CLI 额度",
            0,
        );
        self.add(
            SEND,
            w!("BUTTON"),
            "发送任务",
            WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
        );
        SendMessageW(
            self.at(DIR),
            EM_SETCUEBANNER,
            1,
            w!("可信项目目录，例如 F:\\my-project") as isize,
        );
        SendMessageW(
            self.at(TASK),
            EM_SETCUEBANNER,
            1,
            w!("描述任务，例如：打开 README，解释这个项目的启动流程。") as isize,
        );
        SendMessageW(self.at(TASK), EM_SETLIMITTEXT, 32000, 0);
        SendMessageW(self.at(OUTPUT), EM_SETLIMITTEXT, 8 * 1024 * 1024, 0);
        self.layout(true);
    }
    unsafe fn layout(&mut self, refresh: bool) {
        let h = self.h;
        if refresh {
            let old = self.fonts;
            self.fonts = [(27, 700), (15, 400), (14, 400)].map(|(height, weight)| {
                CreateFontW(
                    -scale(h, height),
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    0,
                    0,
                    CLEARTYPE_QUALITY as u32,
                    0,
                    w!("Microsoft YaHei UI"),
                )
            });
            for i in [
                BRAND,
                SUBTITLE,
                MODE,
                MODE + 1,
                MODE + 2,
                DIR,
                PICK,
                STATUS,
                OUTPUT,
                TASK,
                CONTINUE,
                HINT,
                SEND,
            ] {
                let index = match i {
                    BRAND => 0,
                    HINT | SUBTITLE | STATUS => 2,
                    _ => 1,
                };
                SendMessageW(self.at(i), WM_SETFONT, self.fonts[index] as usize, 1);
            }
            for font in old {
                if !font.is_null() {
                    DeleteObject(font);
                }
            }
        }
        let mut r: RECT = zeroed();
        GetClientRect(h, &mut r);
        let dx = scale(h, 96).max(1);
        let width = (r.right * 96 / dx).max(630);
        let height = (r.bottom * 96 / dx).max(476);
        let place = |id, x, y, w, t| {
            MoveWindow(
                self.at(id),
                scale(h, x),
                scale(h, y),
                scale(h, w),
                scale(h, t),
                1,
            );
        };
        place(BRAND, 24, 16, 185, 45);
        place(SUBTITLE, 205, 29, width - 232, 25);
        for i in 0..3 {
            place(
                MODE + i,
                24 + i * (width - 48) / 3,
                70,
                (width - 48) / 3 - 4,
                28,
            );
        }
        place(DIR, 24, 110, width - 158, 31);
        place(PICK, width - 124, 109, 100, 33);
        place(STATUS, 24, 155, width - 48, 25);
        place(OUTPUT, 24, 184, width - 48, height - 374);
        place(TASK, 24, height - 178, width - 48, 104);
        place(CONTINUE, 24, height - 56, 184, 32);
        place(HINT, 215, height - 50, width - 371, 25);
        place(SEND, width - 144, height - 60, 120, 40);
        for id in [TASK, OUTPUT, DIR] {
            let margin = scale(h, 8) as isize;
            SendMessageW(
                self.at(id),
                EM_SETMARGINS,
                (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
                margin | (margin << 16),
            );
        }
    }
    unsafe fn busy(&self, on: bool) {
        for id in [MODE, MODE + 1, MODE + 2, DIR, PICK] {
            EnableWindow(self.at(id), (!on) as i32);
        }
        EnableWindow(self.at(CONTINUE), (!on && self.session.is_some()) as i32);
        SendMessageW(self.at(TASK), EM_SETREADONLY, on as usize, 0);
        set(self.at(SEND), if on { "停止" } else { "发送任务" });
    }
    unsafe fn submit(&mut self) {
        if self.work.is_some() || self.closing {
            return;
        }
        let prompt = get(self.at(TASK));
        let dir = PathBuf::from(get(self.at(DIR)).trim().trim_matches('"'));
        if prompt.trim().is_empty() {
            set(self.at(STATUS), "请先输入任务。");
            SetFocus(self.at(TASK));
            return;
        }
        if !dir.is_absolute() {
            set(self.at(STATUS), "请选择可信项目目录。");
            SetFocus(self.at(DIR));
            return;
        }
        // Do not dispatch to a previously selected provider if radio events are still queued.
        let mode = self.mode;
        if SendMessageW(self.at(MODE + mode as i32), BM_GETCHECK, 0, 0) != 1 {
            set(self.at(STATUS), "引擎刚刚切换，请确认后再次发送。");
            return;
        }
        let resume = if SendMessageW(self.at(CONTINUE), BM_GETCHECK, 0, 0) == 1 {
            self.session.take()
        } else {
            None
        };
        self.session = None;
        SendMessageW(self.at(CONTINUE), BM_SETCHECK, 0, 0);
        if SetTimer(self.h, 1, 100, None) == 0 {
            set(self.at(STATUS), "无法监控任务，未启动引擎。");
            return;
        }
        self.busy(true);
        set(self.at(OUTPUT), "");
        set(self.at(STATUS), "准备启动引擎…");
        let ctl = Control::default();
        let worker = ctl.clone();
        let join =
            thread::spawn(move || rundeep::run(mode, &dir, &prompt, resume.as_ref(), &worker));
        self.work = Some(Work {
            ctl,
            join,
            start: Instant::now(),
        });
    }
    unsafe fn tick(&mut self) {
        let Some(work) = self.work.as_ref() else {
            return;
        };
        if !work.join.is_finished() {
            let stage = if work.ctl.cancelled() {
                "正在停止"
            } else {
                match work.ctl.stage() {
                    Stage::Starting => "等待引擎响应",
                    Stage::Running => "正在分析",
                    Stage::Tool => "处理工具请求",
                }
            };
            set(
                self.at(STATUS),
                &format!(
                    "{}   /   {}   ·   {} s",
                    self.mode.label(),
                    stage,
                    work.start.elapsed().as_secs()
                ),
            );
            return;
        }
        KillTimer(self.h, 1);
        let work = self.work.take().unwrap();
        let result = work.join.join().unwrap_or(Err("任务线程已结束，请重试。"));
        if self.closing {
            DestroyWindow(self.h);
            return;
        }
        match result {
            Ok(answer) => {
                let response = answer.text.replace("\r\n", "\n").replace('\n', "\r\n");
                set(self.at(OUTPUT), &response);
                self.session = answer.session;
                set(
                    self.at(STATUS),
                    &format!(
                        "{}   /   已返回回答   ·   {:.1} s",
                        self.mode.label(),
                        work.start.elapsed().as_secs_f32()
                    ),
                );
                set(self.at(TASK), "");
            }
            Err(e) => set(self.at(STATUS), e),
        }
        self.busy(false);
        SetFocus(self.at(TASK));
    }
    unsafe fn action(&mut self, id: i32) {
        if let Some(work) = &self.work {
            if id == SEND {
                work.ctl.cancel();
            }
            return;
        }
        if (MODE..MODE + 3).contains(&id) {
            let selected = Mode::ALL[(id - MODE) as usize];
            if selected != self.mode {
                self.mode = selected;
                self.session = None;
                SendMessageW(self.at(CONTINUE), BM_SETCHECK, 0, 0);
                EnableWindow(self.at(CONTINUE), 0);
                set(self.at(OUTPUT), "");
                set(
                    self.at(STATUS),
                    &format!("{}   /   新任务，不共享其他引擎的历史。", self.mode.label()),
                );
            }
        } else if id == SEND {
            self.submit();
        } else if id == PICK {
            self.pick();
        }
    }
    unsafe fn pick(&self) {
        // COM and shell enumeration are outside the startup path.
        if CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) < 0 {
            set(self.at(STATUS), "系统选取器不可用，请直接粘贴路径。");
            return;
        }
        let mut info: BROWSEINFOW = zeroed();
        info.hwndOwner = self.h;
        info.lpszTitle = w!("选择可信项目。发送任务时，官方 CLI 可能读取此目录并使用账户额度。");
        info.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_EDITBOX;
        let pidl = SHBrowseForFolderW(&info);
        if !pidl.is_null() {
            let mut path = vec![0u16; 32768];
            if SHGetPathFromIDListEx(pidl, path.as_mut_ptr(), path.len() as u32, 0) != 0 {
                SetWindowTextW(self.at(DIR), path.as_ptr());
            }
            CoTaskMemFree(pidl.cast());
        }
        CoUninitialize();
        SetFocus(self.at(TASK));
    }
}

pub fn open() {
    // SAFETY: one Win32 GUI thread owns all HWNDs, the queue, and GDI objects.
    // Workers return owned values only; they never retain window pointers.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(null());
        let name = w!("RunDeep.Native");
        let mut class: WNDCLASSW = zeroed();
        class.lpfnWndProc = Some(window);
        class.hInstance = instance;
        class.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        class.hbrBackground = GetSysColorBrush(COLOR_WINDOW);
        class.lpszClassName = name;
        if RegisterClassW(&class) == 0 {
            std::process::exit(3);
        }
        let dpi = GetDpiForSystem() as i32;
        let h = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            name,
            w!("RunDeep"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            900 * dpi / 96,
            680 * dpi / 96,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if h.is_null() {
            std::process::exit(3);
        }
        let mut app = App {
            h,
            fonts: [null_mut(); 3],
            mode: Mode::default(),
            work: None,
            session: None,
            closing: false,
        };
        app.make();
        ShowWindow(h, SW_SHOWNORMAL);
        SetFocus(app.at(TASK));
        RedrawWindow(
            h,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW,
        );
        SetPropW(h, w!("RunDeep.Painted"), h);
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.hwnd == h {
                match msg.message {
                    LAYOUT => {
                        app.layout(msg.wParam != 0);
                        continue;
                    }
                    DO => {
                        app.action(msg.wParam as i32);
                        continue;
                    }
                    WM_TIMER if msg.wParam == 1 => {
                        app.tick();
                        continue;
                    }
                    CLOSE => {
                        if let Some(work) = &app.work {
                            app.closing = true;
                            work.ctl.cancel();
                        } else {
                            DestroyWindow(h);
                        }
                        continue;
                    }
                    _ => {}
                }
            }
            if msg.message == WM_KEYDOWN
                && msg.wParam == VK_RETURN as usize
                && GetKeyState(VK_CONTROL as i32) < 0
            {
                if msg.lParam & (1 << 30) == 0 {
                    app.submit();
                }
                continue;
            }
            if IsDialogMessageW(h, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        for f in app.fonts {
            if !f.is_null() {
                DeleteObject(f);
            }
        }
    }
}
