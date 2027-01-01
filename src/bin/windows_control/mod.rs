//! Reviewed Win32 push buttons only. Never read field values, enumerate other
//! applications' titles, activate a window, or inject desktop-wide input.
use crate::{privacy, takeover::InputStamp};
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{Diagnostics::ProcessSnapshotting::*, Threading::*},
    UI::{Input::KeyboardAndMouse::IsWindowEnabled, WindowsAndMessaging::*},
};

type Result<T> = std::result::Result<T, &'static str>;
const INVALID: &str = "target_unavailable";
const MAX: usize = 32;
fn require(ok: bool) -> Result<()> {
    ok.then_some(()).ok_or(INVALID)
}

#[derive(Default)]
pub(super) struct Session {
    pinned: Option<View>,
    observations: u8,
    stamp: Option<InputStamp>,
    reviewed: Option<Instant>,
}

#[derive(PartialEq)]
struct View {
    pid: u32,
    launched: u64,
    app: String,
    title: String,
    thread: u32,
    window: HWND,
    bounds: Area,
    buttons: Vec<Button>,
}
#[derive(PartialEq)]
struct Button {
    hwnd: HWND,
    id: i32,
    name: String,
    bounds: Area,
    style: i32,
}
#[derive(PartialEq, serde::Serialize)]
struct Area {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl Area {
    fn read(hwnd: HWND) -> Result<Self> {
        let mut r = RECT::default();
        // SAFETY: writable rectangle, synchronous query.
        require(unsafe { GetWindowRect(hwnd, &mut r) } != 0)?;
        let width = r.right.checked_sub(r.left).ok_or(INVALID)?;
        let height = r.bottom.checked_sub(r.top).ok_or(INVALID)?;
        require(width > 0 && height > 0)?;
        Ok(Self {
            x: r.left,
            y: r.top,
            width,
            height,
        })
    }
    fn center(&self) -> POINT {
        POINT {
            x: self.x + self.width / 2,
            y: self.y + self.height / 2,
        }
    }
}

fn owner(hwnd: HWND, pid: u32) -> Result<u32> {
    let mut actual = 0;
    // SAFETY: the OS validates the handle and writes one process ID.
    let tid = unsafe { GetWindowThreadProcessId(hwnd, &mut actual) };
    require(pid != 0 && actual == pid && tid != 0)?;
    Ok(tid)
}

fn text(hwnd: HWND, class: bool) -> Result<String> {
    let mut buf = [0u16; 514];
    // SAFETY: query only the verified target's caption or class into a
    // bounded buffer. No WM_GETTEXT is sent to arbitrary controls.
    let n = unsafe {
        if class {
            GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as _)
        } else {
            GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as _)
        }
    };
    require(n > 0 && n < 513)?;
    let s = String::from_utf16(&buf[..n as usize]).map_err(|_| INVALID)?;
    require(!s.chars().any(char::is_control) && !s.trim().is_empty())?;
    Ok(s)
}

unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> i32 {
    // SAFETY: both enumerators invoke this synchronously with an exclusive
    // pointer to a preallocated Vec. Stop on overflow, never truncate.
    let list = unsafe { &mut *(data as *mut Vec<HWND>) };
    list.push(hwnd);
    i32::from(list.len() <= MAX)
}

fn only_window(process: HANDLE, window: HWND) -> Result<()> {
    let mut snap = null_mut();
    let mut marker = null_mut();
    let mut visible = Vec::<HWND>::with_capacity(MAX + 1);
    // SAFETY: enumerate threads of only the requested process. Snapshot and
    // walk marker are released before returning, including on enumeration errors.
    unsafe {
        require(PssCaptureSnapshot(process, PSS_CAPTURE_THREADS, 0, &mut snap) == 0)?;
        let result = (|| {
            require(PssWalkMarkerCreate(null(), &mut marker) == 0)?;
            for _ in 0..512 {
                let mut row = PSS_THREAD_ENTRY::default();
                let code = PssWalkSnapshot(
                    snap,
                    PSS_WALK_THREADS,
                    marker,
                    (&raw mut row).cast(),
                    size_of_val(&row) as _,
                );
                if code == ERROR_NO_MORE_ITEMS {
                    return require(visible == [window]);
                }
                require(code == 0)?;
                EnumThreadWindows(row.ThreadId, Some(collect), (&raw mut visible) as isize);
                require(visible.len() <= MAX)?;
                visible.retain(|&h| IsWindowVisible(h) != 0);
            }
            Err(INVALID)
        })();
        if !marker.is_null() {
            PssWalkMarkerFree(marker);
        }
        PssFreeSnapshot(GetCurrentProcess(), snap);
        result
    }
}

fn children(root: HWND, pid: u32, thread: u32) -> Result<Vec<Button>> {
    let mut list = Vec::<HWND>::with_capacity(MAX + 1);
    // SAFETY: the callback borrows list only during EnumChildWindows.
    unsafe { EnumChildWindows(root, Some(collect), (&raw mut list) as isize) };
    require(!list.is_empty() && list.len() <= MAX)?;
    let mut buttons = Vec::<Button>::new();
    for hwnd in list {
        // Reject every other class (including password edits, webviews,
        // owner-drawn buttons and nested containers) before reading captions.
        require(owner(hwnd, pid)? == thread && text(hwnd, true)?.eq_ignore_ascii_case("Button"))?;
        let mut class = [0u16; 32];
        // SAFETY: confirm the underlying standard class before reading captions.
        let n = unsafe { RealGetWindowClassW(hwnd, class.as_mut_ptr(), class.len() as _) } as usize;
        require(n == 6 && String::from_utf16_lossy(&class[..n]).eq_ignore_ascii_case("Button"))?;
        // SAFETY: all calls validate the supplied HWND, no borrowed data escapes.
        let (style, id) = unsafe {
            require(
                GetParent(hwnd) == root && IsWindowVisible(hwnd) != 0 && IsWindowEnabled(hwnd) != 0,
            )?;
            let style = GetWindowLongW(hwnd, GWL_STYLE);
            require(
                style as u32 & WS_CHILD != 0
                    && style & (BS_BITMAP | BS_ICON) == 0
                    && matches!(style & BS_TYPEMASK, BS_PUSHBUTTON | BS_DEFPUSHBUTTON),
            )?;
            (style, GetDlgCtrlID(hwnd))
        };
        let name = text(hwnd, false)?;
        let bounds = Area::read(hwnd)?;
        require(
            id > 0
                && name.len() <= 128
                && name.trim() == name
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b" -_.".contains(&b))
                && !privacy::blocked("Button", "", &name)
                && !buttons
                    .iter()
                    .any(|b| b.id == id || b.name.eq_ignore_ascii_case(&name)),
        )?;
        // SAFETY: hit testing does not move the pointer or send input.
        require(unsafe { WindowFromPoint(bounds.center()) } == hwnd)?;
        buttons.push(Button {
            hwnd,
            id,
            name,
            bounds,
            style,
        });
    }
    Ok(buttons)
}

impl View {
    fn read(pid: u32) -> Result<Self> {
        // SAFETY: handles are queried synchronously. Process ownership is
        // checked before inspecting any caption. The process handle is RAII.
        unsafe {
            let window = GetForegroundWindow();
            let thread = owner(window, pid)?;
            let raw = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
            require(!raw.is_null())?;
            let process = OwnedHandle::from_raw_handle(raw);
            let mut times = [FILETIME::default(); 4];
            require(
                GetProcessTimes(
                    raw,
                    &mut times[0],
                    &mut times[1],
                    &mut times[2],
                    &mut times[3],
                ) != 0,
            )?;
            let launched =
                (u64::from(times[0].dwHighDateTime) << 32) | u64::from(times[0].dwLowDateTime);
            let mut buf = vec![0u16; 32768];
            let mut n = buf.len() as u32;
            require(QueryFullProcessImageNameW(raw, 0, buf.as_mut_ptr(), &mut n) != 0)?;
            let path = OsString::from_wide(&buf[..n as usize]);
            let app = Path::new(&path)
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or(INVALID)?
                .to_owned();
            require(!privacy::blocked(&app, &app, ""))?;
            only_window(process.as_raw_handle(), window)?;
            let style = GetWindowLongW(window, GWL_STYLE) as u32;
            let ex = GetWindowLongW(window, GWL_EXSTYLE) as u32;
            require(
                style & (WS_POPUP | WS_CHILD | WS_CAPTION | WS_SYSMENU) == WS_CAPTION | WS_SYSMENU
                    && ex
                        & (WS_EX_DLGMODALFRAME
                            | WS_EX_TOOLWINDOW
                            | WS_EX_NOACTIVATE
                            | WS_EX_LAYERED
                            | WS_EX_TRANSPARENT)
                        == 0
                    && GetWindow(window, GW_OWNER).is_null()
                    && GetLastActivePopup(window) == window
                    && IsIconic(window) == 0
                    && IsWindowEnabled(window) != 0
                    && text(window, true)? != "#32770",
            )?;
            let mut gui = GUITHREADINFO {
                cbSize: size_of::<GUITHREADINFO>() as _,
                ..Default::default()
            };
            require(
                GetGUIThreadInfo(thread, &mut gui) != 0
                    && gui.hwndActive == window
                    && gui.hwndCapture.is_null()
                    && gui.flags
                        & (GUI_INMENUMODE
                            | GUI_INMOVESIZE
                            | GUI_POPUPMENUMODE
                            | GUI_SYSTEMMENUMODE)
                        == 0,
            )?;
            let title = text(window, false)?;
            require(!privacy::blocked(&app, &app, &title))?;
            let bounds = Area::read(window)?;
            let buttons = children(window, pid, thread)?;
            for button in &buttons {
                require(owner(button.hwnd, pid)? == thread)?;
            }
            require(
                window == GetForegroundWindow()
                    && owner(window, pid)? == thread
                    && text(window, false)? == title,
            )?;
            Ok(Self {
                pid,
                launched,
                app,
                title,
                thread,
                window,
                bounds,
                buttons,
            })
        }
    }

    fn root(&self) -> Value {
        // Keep the real caption in memory for comparison only.
        json!({"pid":self.pid,"window_id":self.window as usize as u32,"launched":self.launched,
            "app_name":self.app,"bundle_id":self.app,"title":"","bounds":self.bounds})
    }

    fn outline(&self) -> Value {
        let mut nodes = vec![
            json!({"role":"AXWindow","name":"","ref":"c1","subrole":"AXStandardWindow","bounds":self.bounds}),
        ];
        for (i, b) in self.buttons.iter().enumerate() {
            nodes.push(
                json!({"role":"AXButton","ref":format!("c{}",i+2),"name":b.name,"enabled":true,
                "identity":format!("{}:{}",b.hwnd as usize,b.id),"bounds":b.bounds}),
            );
        }
        json!({"front_window":self.root(),"outline":nodes,"truncated":false})
    }
}

impl Session {
    pub(super) fn request(&mut self, r: &Value) -> Result<Value> {
        let result = self.handle(r);
        if result.is_err() {
            *self = Self::default();
        }
        result
    }

    fn handle(&mut self, r: &Value) -> Result<Value> {
        let command = r["cmd"].as_str().ok_or(INVALID)?;
        if command == "health" {
            *self = Self::default();
            return Ok(json!({"ax_trusted":true,"screen_capture":false,"interrupt":false}));
        }
        if command == "ax_press" {
            // Consume even on failed dispatch. Never retry a timed-out click.
            let state = std::mem::take(self);
            let view = state.pinned.ok_or(INVALID)?;
            require(
                state.observations >= 2
                    && state.reviewed.ok_or(INVALID)?.elapsed() < Duration::from_secs(4),
            )?;
            let target = view
                .buttons
                .iter()
                .enumerate()
                .find(|(i, _)| r["ref"] == format!("c{}", i + 2))
                .ok_or(INVALID)?
                .1;
            require(View::read(view.pid)? == view)?;
            let mut result = 0;
            // SAFETY: one bounded button message, no pointers or global input.
            unsafe {
                require(
                    GetForegroundWindow() == view.window
                        && owner(target.hwnd, view.pid)? == view.thread
                        && WindowFromPoint(target.bounds.center()) == target.hwnd,
                )?;
                state.stamp.ok_or(INVALID)?.check()?;
                require(
                    SendMessageTimeoutW(
                        target.hwnd,
                        BM_CLICK,
                        0,
                        0,
                        SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT | SMTO_BLOCK,
                        1000,
                        &mut result,
                    ) != 0,
                )?;
            }
            return Ok(json!({"dispatched":true}));
        }
        require(matches!(command, "ax_windows" | "ax_snapshot"))?;
        let pid = r["pid"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or(INVALID)?;
        let stamp = InputStamp::now();
        let view = View::read(pid)?;
        require(self.pinned.as_ref().is_none_or(|old| old == &view))?;
        if command == "ax_windows" {
            let root = view.root();
            self.pinned = Some(view);
            return Ok(json!({"roots":[root]}));
        }
        require(
            self.pinned.is_some()
                && r["max_nodes"]
                    .as_u64()
                    .is_some_and(|n| n > view.buttons.len() as u64 && n <= 150),
        )?;
        self.observations = self.observations.saturating_add(1);
        self.stamp = Some(stamp);
        self.reviewed = Some(Instant::now());
        Ok(view.outline())
    }
}
