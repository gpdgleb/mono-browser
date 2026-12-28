use crate::{enqueue, resident, shield};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    core::{Interface, Result, BOOL, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::{
            GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        },
        UI::{HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

#[cfg(all(mono_portrait, not(feature = "distribution")))]
fn default_picture() -> String {
    concat!(
        "data:image/jpeg;base64,",
        include_str!("../ui/portrait.b64")
    )
    .into()
}

#[cfg(any(not(mono_portrait), feature = "distribution"))]
fn default_picture() -> String {
    format!(
        "data:image/svg+xml,{}",
        include_str!("../ui/landscape.svg")
            .replace('#', "%23")
            .replace('"', "%22")
            .replace('<', "%3C")
            .replace('>', "%3E")
            .replace('\n', "")
    )
}

fn valid_picture(s: &str) -> bool {
    s.len() <= 1_500_000
        && s.starts_with("data:image/jpeg;base64,/9j/")
        && s[23..]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))
}

fn save_picture(folder: &std::path::Path, s: &str) -> std::io::Result<()> {
    let path = folder.join("home-picture.txt");
    if s.is_empty() {
        return match fs::remove_file(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        };
    }
    if !valid_picture(s) {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let tmp = folder.join(format!("picture-{}.tmp", std::process::id()));
    fs::write(&tmp, s)?;
    fs::rename(tmp, path)
}

const SLEEP_AFTER: Duration = Duration::from_secs(10);
type Id = u64;
pub enum Event {
    Environment(ICoreWebView2Environment),
    Created(Id, ICoreWebView2Controller),
    Failed(Id),
    Command(Value),
    Notify(Value),
    Suspended(Id, bool),
    Fullscreen(Id),
    Resize,
    Move,
    Tick,
    Renderers(
        ICoreWebView2ProcessExtendedInfoCollection,
        resident::Candidates,
        std::time::SystemTime,
    ),
}
struct View {
    ctrl: ICoreWebView2Controller,
    web: ICoreWebView2,
    inactive: Option<Instant>,
    suspending: bool,
    asleep: bool,
    reduced: bool,
    last_reduction: Option<Instant>,
}
impl Drop for View {
    fn drop(&mut self) {
        unsafe {
            let _ = self.ctrl.Close();
        }
    }
}
impl View {
    unsafe fn focus(&self) -> Result<()> {
        self.ctrl
            .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)
    }
    unsafe fn low_memory(&self, low: bool) {
        if let Ok(v) = self.web.cast::<ICoreWebView2_19>() {
            let _ = v.SetMemoryUsageTargetLevel(if low {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
            } else {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
            });
        }
    }
    unsafe fn resume(&mut self) {
        if self.asleep || self.suspending {
            self.low_memory(false);
            if let Ok(v) = self.web.cast::<ICoreWebView2_3>() {
                let _ = v.Resume();
            }
            self.asleep = false;
        }
    }
    unsafe fn suspend(&mut self, hwnd: HWND, id: Id) {
        if self.asleep
            || self.suspending
            || !self.inactive.is_some_and(|t| t.elapsed() >= SLEEP_AFTER)
        {
            return;
        }
        let mut playing = BOOL::default();
        if self
            .web
            .cast::<ICoreWebView2_8>()
            .and_then(|w| w.IsDocumentPlayingAudio(&mut playing))
            .is_err()
            || playing.as_bool()
        {
            return;
        }
        if let Ok(v) = self.web.cast::<ICoreWebView2_3>() {
            self.suspending = v
                .TrySuspend(&TrySuspendCompletedHandler::create(Box::new(
                    move |status, ok| {
                        enqueue(hwnd, Event::Suspended(id, status.is_ok() && ok));
                        Ok(())
                    },
                )))
                .is_ok();
        }
    }
}

pub struct Browser {
    private: bool,
    minimized: bool,
    rules: shield::Rules,
    passwords: bool,
    prefs: Value,
    content: HWND,
    hwnd: HWND,
    env: Option<ICoreWebView2Environment>,
    views: HashMap<Id, View>, // id 0 is the trusted browser UI
    pending: HashMap<Id, String>,
    active: Id,
    fullscreen: Option<(i32, WINDOWPLACEMENT)>,
    panel: bool,
    eco: bool,
    store: Option<(
        Id,
        String,
        std::thread::JoinHandle<std::result::Result<crate::extensions::Pending, &'static str>>,
    )>,
    folder: PathBuf,
}
impl Browser {
    pub unsafe fn start(hwnd: HWND, folder: PathBuf, private: bool) -> Result<Self> {
        let options = CoreWebView2EnvironmentOptions::default();
        options.set_are_browser_extensions_enabled(true);
        let options: ICoreWebView2EnvironmentOptions = options.into();
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            &HSTRING::from(folder.join("WebView").as_os_str()),
            &options,
            &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |hr, env| {
                if let (Ok(()), Some(e)) = (hr, env) {
                    enqueue(hwnd, Event::Environment(e))
                } else {
                    enqueue(hwnd, Event::Failed(0))
                }
                Ok(())
            })),
        )?;
        // Keep untrusted content clipped below the toolbar, above the full-window shell.
        let content = CreateWindowExW(
            Default::default(),
            windows::core::w!("STATIC"),
            PCWSTR::null(),
            WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
            0,
            0,
            0,
            0,
            Some(hwnd),
            None,
            None,
            None,
        )?;
        let mut prefs: Value = fs::read(folder.join("preferences.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .filter(Value::is_object)
            .unwrap_or(json!({}));
        if private {
            // Copy only presentation / engine preferences, never normal browsing data.
            prefs
                .as_object_mut()
                .unwrap()
                .retain(|k, _| matches!(k.as_str(), "portrait" | "engine" | "eco" | "motion"));
        }
        let rules = std::rc::Rc::new(std::cell::RefCell::new(shield::Policy::from_prefs(&prefs)));
        Ok(Self {
            private,
            minimized: false,
            rules,
            passwords: !private && prefs["passwords"] == true,
            prefs,
            content,
            hwnd,
            env: None,
            views: HashMap::new(),
            pending: HashMap::new(),
            active: 0,
            fullscreen: None,
            panel: false,
            store: None,
            eco: true,
            folder,
        })
    }
    unsafe fn create(&self, id: Id) -> Result<()> {
        let hwnd = self.hwnd;
        let parent = if id == 0 { hwnd } else { self.content };
        let env = self.env.as_ref().unwrap();
        let done = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
            move |hr, controller| {
                if let (Ok(()), Some(c)) = (hr, controller) {
                    enqueue(hwnd, Event::Created(id, c))
                } else {
                    enqueue(hwnd, Event::Failed(id))
                }
                Ok(())
            },
        ));
        if self.private {
            let v = env.cast::<ICoreWebView2Environment10>()?;
            let options = v.CreateCoreWebView2ControllerOptions()?;
            options.SetProfileName(windows::core::w!("MonoPrivate"))?;
            options.SetIsInPrivateModeEnabled(true)?;
            v.CreateCoreWebView2ControllerWithOptions(parent, &options, &done)
        } else {
            env.CreateCoreWebView2Controller(parent, &done)
        }
    }
    unsafe fn password_setting(web: &ICoreWebView2, enabled: bool) -> Result<bool> {
        let settings = web.Settings()?.cast::<ICoreWebView2Settings4>()?;
        settings.SetIsPasswordAutosaveEnabled(enabled)?;
        let mut applied = BOOL::default();
        settings.IsPasswordAutosaveEnabled(&mut applied)?;
        Ok(applied.as_bool())
    }
    unsafe fn clear_passwords(&self) -> Result<()> {
        let hwnd = self.hwnd;
        self.views[&0]
            .web
            .cast::<ICoreWebView2_13>()?
            .Profile()?
            .cast::<ICoreWebView2Profile2>()?
            .ClearBrowsingData(
                COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE,
                &ClearBrowsingDataCompletedHandler::create(Box::new(move |hr| {
                    enqueue(
                        hwnd,
                        Event::Notify(json!({"event":"cleared","ok":hr.is_ok()})),
                    );
                    Ok(())
                })),
            )
    }
    unsafe fn post(&self, data: Value) {
        if let Some(ui) = self.views.get(&0) {
            let _ = ui
                .web
                .PostWebMessageAsJson(&HSTRING::from(data.to_string()));
        }
    }
    pub unsafe fn report(&self, e: &windows::core::Error) {
        if self.views.contains_key(&0) {
            self.post(json!({"event":"note","text":format!("Ошибка WebView2 · {}",e.code())}));
        } else {
            MessageBoxW(
                Some(self.hwnd),
                &HSTRING::from(format!("Не удалось создать окно браузера.\n{e}")),
                windows::core::w!("Mono"),
                MB_ICONERROR,
            );
            let _ = DestroyWindow(self.hwnd);
        }
    }
    unsafe fn fullscreen(&mut self, enter: bool) -> Result<()> {
        if enter == self.fullscreen.is_some() {
            return Ok(());
        }
        let hwnd = self.hwnd;
        if enter {
            let mut monitor = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            GetMonitorInfoW(
                MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
                &mut monitor,
            )
            .ok()?;
            let r = monitor.rcMonitor;
            let mut placement = WINDOWPLACEMENT {
                length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            GetWindowPlacement(hwnd, &mut placement)?;
            let style = GetWindowLongW(hwnd, GWL_STYLE);
            self.fullscreen = Some((style, placement));
            SetWindowLongW(
                hwnd,
                GWL_STYLE,
                ((style as u32 & !(WS_OVERLAPPEDWINDOW.0 | WS_MAXIMIZE.0)) | WS_POPUP.0) as i32,
            );
            SetWindowPos(
                hwnd,
                Some(HWND_TOP),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_FRAMECHANGED | SWP_NOACTIVATE,
            )?;
        } else if let Some((style, placement)) = self.fullscreen.take() {
            SetWindowLongW(hwnd, GWL_STYLE, style);
            SetWindowPlacement(hwnd, &placement)?;
            SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            )?;
        }
        self.resize()
    }
    unsafe fn leave_video(&mut self) -> Result<()> {
        if self.fullscreen.is_some() {
            if let Some(page) = self.views.get(&self.active) {
                let _ = page.web.ExecuteScript(
                    windows::core::w!("if(document.fullscreenElement)document.exitFullscreen()"),
                    None,
                );
            }
            self.fullscreen(false)?;
        }
        Ok(())
    }
    unsafe fn resize(&self) -> Result<()> {
        if IsIconic(self.hwnd).as_bool() {
            return Ok(());
        }
        let mut r = RECT::default();
        GetClientRect(self.hwnd, &mut r)?;
        let dpi = GetDpiForWindow(self.hwnd) as i32;
        if let Some(shell) = self.views.get(&0) {
            shell
                .ctrl
                .SetIsVisible(self.fullscreen.is_none() && !self.minimized)?;
            // The page occupies a separate native surface. Don't rasterize a second
            // full screen behind it when the side panel is closed.
            let mut bar = r;
            if !self.panel && self.active != 0 && self.views.contains_key(&self.active) {
                bar.bottom = (94 * dpi + 48) / 96;
            }
            shell.ctrl.SetBounds(bar)?
        }
        if self.active != 0 {
            if let Some(page) = self.views.get(&self.active) {
                if self.fullscreen.is_none() {
                    r.top = (94 * dpi + 48) / 96;
                }
                if self.panel && self.fullscreen.is_none() {
                    r.right -= (340 * dpi + 48) / 96;
                }
                SetWindowPos(
                    self.content,
                    Some(HWND_TOP),
                    0,
                    r.top,
                    r.right,
                    r.bottom - r.top,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )?;
                r.bottom -= r.top;
                r.top = 0;
                page.ctrl.SetBounds(r)?;
            } else {
                let _ = ShowWindow(self.content, SW_HIDE);
            }
        }
        Ok(())
    }
    unsafe fn activate(&mut self, id: Id) -> Result<()> {
        let prev = self.active;
        if prev != id {
            self.leave_video()?;
        }
        self.active = id;
        if prev != 0 && prev != id {
            if let Some(old) = self.views.get_mut(&prev) {
                old.ctrl.SetIsVisible(false)?;
                old.inactive = Some(Instant::now());
            }
        }
        self.resize()?;
        if let Some(page) = self.views.get_mut(&id) {
            page.inactive = None;
            page.reduced = false;
            page.resume();
            page.ctrl.SetIsVisible(!self.minimized)?;
            let _ = page.focus();
            self.post(json!({"event":"sleep","id":id,"value":false}));
        } else if let Some(shell) = self.views.get(&0) {
            let _ = shell.focus();
        }
        Ok(())
    }
    unsafe fn attach(&mut self, id: Id, ctrl: ICoreWebView2Controller) -> Result<()> {
        let web = ctrl.CoreWebView2()?;
        let view = View {
            ctrl,
            web,
            inactive: None,
            suspending: false,
            asleep: false,
            reduced: false,
            last_reduction: None,
        };
        view.ctrl.SetIsVisible(false)?;
        keys(self.hwnd, &view.ctrl)?;
        if let Ok(ctrl2) = view.ctrl.cast::<ICoreWebView2Controller2>() {
            ctrl2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                A: 255,
                R: 16,
                G: 16,
                B: 18,
            })?;
        }
        if self.private {
            let profile = view.web.cast::<ICoreWebView2_13>()?.Profile()?;
            let mut actual = BOOL::default();
            profile.IsInPrivateModeEnabled(&mut actual)?;
            if !actual.as_bool() {
                return Err(E_ACCESSDENIED.into());
            }
            let settings = view.web.Settings()?.cast::<ICoreWebView2Settings4>()?;
            settings.SetIsGeneralAutofillEnabled(false)?;
            settings.SetIsPasswordAutosaveEnabled(false)?;
        }
        if id == 0 {
            if !self.private {
                self.passwords = Self::password_setting(&view.web, self.passwords)?;
                self.prefs["passwords"] = json!(self.passwords);
            }
            wire_shell(self.hwnd, &view.web)?;
            let html = include_str!("../ui/index.html")
                .replace("/*CSS*/", include_str!("../ui/style.css"))
                .replace("/*PORTRAIT*/", &default_picture())
                .replace(
                    "/*JS*/",
                    concat!(
                        include_str!("../ui/art.js"),
                        "\n",
                        include_str!("../ui/tabs.js"),
                        "\n",
                        include_str!("../ui/panels.js"),
                        "\n",
                        include_str!("../ui/shortcuts.js"),
                        "\n",
                        include_str!("../ui/extensions.js"),
                        "\n",
                        include_str!("../ui/browser.js")
                    ),
                );
            view.web.NavigateToString(&HSTRING::from(html))?;
            view.ctrl.SetIsVisible(true)?;
            self.views.insert(0, view);
            self.resize()?;
        } else if let Some(url) = self.pending.remove(&id) {
            wire_page(self.hwnd, id, &view.web)?;
            shield::install(
                self.hwnd,
                id,
                &view.web,
                self.env.as_ref().unwrap(),
                self.rules.clone(),
            )?;
            view.web.Navigate(&HSTRING::from(url))?;
            self.views.insert(id, view);
            if self.active == id {
                self.activate(id)?
            } else {
                self.views.get_mut(&id).unwrap().inactive = Some(Instant::now())
            }
        }
        Ok(())
    }
    fn recent(&self) -> Option<u64> {
        self.views
            .iter()
            .filter_map(|(&id, v)| {
                v.inactive
                    .filter(|time| time.elapsed() < Duration::from_secs(24))
                    .map(|time| (time, id))
            })
            .max()
            .map(|(_, id)| id)
    }
    unsafe fn reduce_background(&mut self) {
        let recent = self.recent();
        let mut ids = resident::Candidates::new();
        for (&id, v) in &mut self.views {
            if id == 0
                || id == self.active
                || Some(id) == recent
                || !v.asleep
                || v.reduced
                || v.last_reduction
                    .is_some_and(|at| at.elapsed() < Duration::from_secs(90))
                || v.suspending
            {
                continue;
            }
            v.reduced = true;
            v.last_reduction = Some(Instant::now());
            let mut frame = 0;
            if v.web
                .cast::<ICoreWebView2_20>()
                .and_then(|page| page.FrameId(&mut frame))
                .is_ok()
            {
                ids.insert(frame, id);
            }
        }
        if !ids.is_empty() {
            if let Some(env) = &self.env {
                let _ = resident::snapshot(env, self.hwnd, ids);
            }
        }
    }
    pub unsafe fn handle(&mut self, event: Event) -> Result<()> {
        if matches!(&event, Event::Tick) && self.store.as_ref().is_some_and(|s| s.2.is_finished()) {
            let (id, expected, job) = self.store.take().unwrap();
            let result = job.join().unwrap_or(Err("Проверка расширения прервана."));
            if self.active != id || self.current_store_id().as_deref() != Some(&expected) {
                self.post(json!({"event":"storeCancel"}));
            } else if let Ok(ready) = result {
                if crate::extensions::from_store(
                    self.hwnd,
                    &self.views[&0].web,
                    &self.folder,
                    ready,
                )
                .is_err()
                {
                    self.post(json!({"event":"extDone","ok":false}));
                }
            } else if let Err(message) = result {
                self.post(json!({"event":"storeError","message":message}));
            }
        }
        match event {
            Event::Environment(env) => {
                self.env = Some(env);
                self.create(0)?
            }
            Event::Created(id, c) => {
                if let Err(err) = self.attach(id, c) {
                    if id > 0 {
                        self.pending.remove(&id);
                        self.post(json!({"event":"close","id":id}));
                    }
                    return Err(err);
                }
            }
            Event::Failed(0) => return Err(E_FAIL.into()),
            Event::Failed(id) => {
                self.pending.remove(&id);
                self.post(json!({"event":"close","id":id}));
                return Err(E_FAIL.into());
            }
            Event::Fullscreen(id) => {
                if id == self.active {
                    if let Some(page) = self.views.get(&id) {
                        let mut full = BOOL::default();
                        page.web.ContainsFullScreenElement(&mut full)?;
                        self.fullscreen(full.as_bool())?;
                    }
                }
            }
            Event::Resize => {
                let minimized = IsIconic(self.hwnd).as_bool();
                if self.minimized != minimized {
                    self.minimized = minimized;
                    for id in [0, self.active] {
                        if let Some(v) = self.views.get(&id) {
                            if id == 0 {
                                v.low_memory(minimized && self.eco);
                            }
                            v.ctrl.SetIsVisible(!minimized)?;
                        }
                    }
                }
                self.resize()?
            }
            Event::Move => {
                for v in self.views.values() {
                    let _ = v.ctrl.NotifyParentWindowPositionChanged();
                }
            }
            Event::Notify(v) => self.post(v),
            Event::Command(cmd) => self.command(cmd)?,
            Event::Renderers(list, mut ids, time) if self.eco => {
                let recent = self.recent();
                ids.retain(|_, id| {
                    *id != self.active
                        && Some(*id) != recent
                        && self
                            .views
                            .get(id)
                            .is_some_and(|v| v.asleep && v.reduced && !v.suspending)
                });
                resident::reduce(list, &ids, time);
            }
            Event::Tick if self.eco => {
                self.reduce_background();
                for (id, v) in &mut self.views {
                    if *id != 0 && *id != self.active {
                        v.suspend(self.hwnd, *id);
                    }
                }
            }
            Event::Suspended(id, ok) => {
                if let Some(v) = self.views.get_mut(&id) {
                    v.suspending = false;
                    v.asleep = ok;
                    if ok && self.eco && self.active != id {
                        v.low_memory(true);
                    }
                    if !self.eco || self.active == id {
                        v.resume()
                    }
                    let sleeping = v.asleep;
                    self.post(json!({"event":"sleep","id":id,"value":sleeping}));
                }
            }
            _ => {}
        }
        Ok(())
    }
    unsafe fn current_store_id(&self) -> Option<String> {
        let mut p = PWSTR::null();
        self.views.get(&self.active)?.web.Source(&mut p).ok()?;
        crate::store::id(&take_pwstr(p)).map(str::to_owned)
    }
    unsafe fn command(&mut self, c: Value) -> Result<()> {
        let op = c["op"].as_str().unwrap_or_default();
        let id = c["id"].as_u64().unwrap_or_default();
        let hwnd = self.hwnd;
        let file = self.folder.join("preferences.json");
        match op {
            "store" if !self.private && self.store.is_none() => {
                if let Some(ext) = self.current_store_id().filter(|key| c["ext"] == *key) {
                    let root = self.folder.join("Extensions");
                    self.store = Some((
                        self.active,
                        ext.clone(),
                        std::thread::spawn(move || crate::extensions::download(&ext, &root)),
                    ));
                } else {
                    self.post(json!({"event":"storeCancel"}));
                }
            }
            "extensions" if !self.private => {
                if crate::extensions::command(
                    hwnd,
                    &self.views[&0].web,
                    self.env.as_ref().unwrap(),
                    &self.folder,
                    &c,
                )
                .is_err()
                {
                    self.post(json!({"event":"note","text":"Не удалось выполнить действие. Проверьте WebView2 и файлы расширения."}));
                }
            }
            "init" => {
                let data = self.prefs.take();
                let updates = cfg!(feature = "distribution")
                    && !self.private
                    && std::env::current_exe()
                        .is_ok_and(|e| e.with_file_name("MonoUpdate.exe").is_file());
                let status = if updates {
                    fs::read_to_string(self.folder.join("update-status.txt")).ok()
                } else {
                    None
                };
                let picture = fs::read_to_string(self.folder.join("home-picture.txt"))
                    .ok()
                    .filter(|s| valid_picture(s));
                self.post(json!({"event":"init","updates":updates,"status":status,"picture":picture,"data":data,"private":self.private,"domains":shield::count()}));
                self.resize()?;
            }
            "private" => {
                std::process::Command::new(std::env::current_exe()?)
                    .arg("--private")
                    .spawn()?;
            }
            "passwords" if !self.private => {
                self.passwords = Self::password_setting(&self.views[&0].web, c["enabled"] == true)?;
                self.post(json!({"event":"passwords","enabled":self.passwords}));
            }
            "clear-passwords" if !self.private && c["confirmed"] == true => {
                self.clear_passwords()?
            }
            "rules" => *self.rules.borrow_mut() = shield::Policy::from_prefs(&c),
            "picture" if !self.private => {
                let ok = c["data"]
                    .as_str()
                    .is_some_and(|s| save_picture(&self.folder, s).is_ok());
                self.post(json!({"event":"picture","ok":ok}));
            }
            "save" if !self.private => {
                let temp = self
                    .folder
                    .join(format!("preferences-{}.tmp", std::process::id()));
                let mut data = c["data"].clone();
                if !data.is_object() {
                    return Ok(());
                }
                data["passwords"] = json!(self.passwords);
                fs::write(&temp, data.to_string())?;
                fs::rename(temp, file)?;
            }
            "unload" if c["confirmed"] == true => {
                let mut removed = Vec::new();
                for tab in c["ids"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_u64)
                {
                    if tab == 0 || tab == self.active {
                        continue;
                    }
                    if self
                        .views
                        .get(&tab)
                        .is_some_and(|v| v.asleep && !v.suspending)
                    {
                        self.views.remove(&tab);
                        removed.push(tab);
                    }
                }
                self.post(json!({"event":"unloaded","ids":removed}));
            }
            "focus" => {
                self.leave_video()?;
                self.views[&0].focus()?;
            }
            "show" if id > 0 => self.activate(id)?,
            "close" if id > 0 => {
                if id == self.active {
                    self.leave_video()?;
                }
                self.pending.remove(&id);
                self.views.remove(&id);
            }
            "visit" if id > 0 => {
                let url = c["url"].as_str().unwrap_or_default();
                if !is_web(url) && (self.private || !extension_page(url)) {
                    return Ok(());
                }
                if let Some(page) = self.views.get(&id) {
                    page.web.Navigate(&HSTRING::from(url))?;
                } else if self.pending.insert(id, url.to_string()).is_none() {
                    if let Err(err) = self.create(id) {
                        self.pending.remove(&id);
                        self.post(json!({"event":"close","id":id}));
                        return Err(err);
                    }
                }
            }
            "panel" => {
                let open = c["open"] == true;
                if open {
                    self.leave_video()?;
                }
                if open != self.panel {
                    self.panel = open;
                    self.resize()?
                }
            }
            "eco" => {
                self.eco = c["enabled"] == true;
                if !self.eco {
                    let mut resumed = Vec::new();
                    for (id, v) in &mut self.views {
                        if v.asleep {
                            resumed.push(*id)
                        }
                        v.resume();
                    }
                    for id in resumed {
                        self.post(json!({"event":"sleep","id":id,"value":false}))
                    }
                }
            }
            "downloads" => {
                let v = self.views.get(&self.active).unwrap_or(&self.views[&0]);
                v.web
                    .cast::<ICoreWebView2_9>()?
                    .OpenDefaultDownloadDialog()?;
            }
            "drag" => {
                let _ = ReleaseCapture();
                let mut pt = POINT::default();
                GetCursorPos(&mut pt)?;
                let xy = LPARAM(((pt.y as u16 as isize) << 16) | (pt.x as u16 as isize));
                PostMessageW(Some(hwnd), WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), xy)?;
            }
            "min" => {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            }
            "max" => {
                let _ = ShowWindow(
                    hwnd,
                    if IsZoomed(hwnd).as_bool() {
                        SW_RESTORE
                    } else {
                        SW_MAXIMIZE
                    },
                );
            }
            "quit" => {
                DestroyWindow(hwnd)?;
            }
            _ if id > 0 => {
                if let Some(v) = self.views.get(&id) {
                    match op {
                        "back" => v.web.GoBack()?,
                        "forward" => v.web.GoForward()?,
                        "reload" => v.web.Reload()?,
                        "stop" => v.web.Stop()?,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}

fn extension_page(url: &str) -> bool {
    url.strip_prefix("chrome-extension://")
        .and_then(|s| s.split_once('/'))
        .is_some_and(|(id, path)| {
            id.len() == 32
                && id.bytes().all(|b| (b'a'..=b'p').contains(&b))
                && !path.is_empty()
                && !url.chars().any(char::is_control)
        })
}
fn is_web(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://"))
        && !url.chars().any(char::is_control)
}

unsafe fn wire_shell(hwnd: HWND, web: &ICoreWebView2) -> Result<()> {
    let settings = web.Settings()?;
    settings.SetAreDefaultContextMenusEnabled(false)?;
    settings.SetAreDevToolsEnabled(false)?;
    settings.SetIsZoomControlEnabled(false)?;
    settings
        .cast::<ICoreWebView2Settings3>()?
        .SetAreBrowserAcceleratorKeysEnabled(false)?;
    let mut token = 0;
    let mut first = true;
    web.add_NavigationStarting(
        &NavigationStartingEventHandler::create(Box::new(move |_, a| {
            if let Some(a) = a {
                let mut p = PWSTR::null();
                a.Uri(&mut p)?;
                let uri = take_pwstr(p);
                if !first
                    || !(uri == "about:blank"
                        || uri.starts_with("data:text/html;charset=utf-8;base64,"))
                {
                    a.SetCancel(true)?
                }
                first = false;
            }
            Ok(())
        })),
        &mut token,
    )?;
    web.add_NewWindowRequested(
        &NewWindowRequestedEventHandler::create(Box::new(|_, a| {
            if let Some(a) = a {
                a.SetHandled(true)?
            }
            Ok(())
        })),
        &mut token,
    )?;
    web.add_WebMessageReceived(
        &WebMessageReceivedEventHandler::create(Box::new(move |_, a| {
            if let Some(a) = a {
                let mut p = PWSTR::null();
                a.Source(&mut p)?;
                if take_pwstr(p) != "about:blank" {
                    return Ok(());
                }
                a.WebMessageAsJson(&mut p)?;
                if let Ok(c) = serde_json::from_str(&take_pwstr(p)) {
                    enqueue(hwnd, Event::Command(c))
                }
            }
            Ok(())
        })),
        &mut token,
    )?;
    Ok(())
}

unsafe fn state(
    hwnd: HWND,
    id: Id,
    web: Option<ICoreWebView2>,
    busy: Option<bool>,
    record: bool,
) -> Result<()> {
    if let Some(web) = web {
        let mut p = PWSTR::null();
        web.Source(&mut p)?;
        let url = take_pwstr(p);
        web.DocumentTitle(&mut p)?;
        let title = take_pwstr(p);
        let mut back = BOOL::default();
        let mut forward = BOOL::default();
        web.CanGoBack(&mut back)?;
        web.CanGoForward(&mut forward)?;
        enqueue(
            hwnd,
            Event::Notify(json!({"event":"state","id":id,
            "url":if is_web(&url){&url}else{""},"title":title,
            "back":back.as_bool(),"forward":forward.as_bool(),"busy":busy,"record":record})),
        );
    }
    Ok(())
}

unsafe fn wire_page(hwnd: HWND, id: Id, web: &ICoreWebView2) -> Result<()> {
    // Remote sites never receive a native messaging channel.
    web.Settings()?.SetIsWebMessageEnabled(false)?;
    if let Ok(settings) = web.Settings()?.cast::<ICoreWebView2Settings3>() {
        settings.SetAreBrowserAcceleratorKeysEnabled(true)?;
    }
    let mut token = 0;
    if let Ok(f) = web.cast::<ICoreWebView2_15>() {
        f.add_FaviconChanged(
            &FaviconChangedEventHandler::create(Box::new(move |w, _| {
                if let Some(w) = w {
                    let _ = favicon(hwnd, id, &w);
                }
                Ok(())
            })),
            &mut token,
        )?;
    }
    web.add_ContainsFullScreenElementChanged(
        &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |_, _| {
            enqueue(hwnd, Event::Fullscreen(id));
            Ok(())
        })),
        &mut token,
    )?;
    web.add_NavigationStarting(
        &NavigationStartingEventHandler::create(Box::new(move |w, a| {
            if let Some(a) = a {
                let mut p = PWSTR::null();
                a.Uri(&mut p)?;
                let dest = take_pwstr(p);
                if !is_web(&dest) && !extension_page(&dest) {
                    a.SetCancel(true)?;
                    return Ok(());
                }
            }
            state(hwnd, id, w, Some(true), false)
        })),
        &mut token,
    )?;
    web.add_NavigationCompleted(
        &NavigationCompletedEventHandler::create(Box::new(move |w, a| {
            let mut ok = BOOL::default();
            if let Some(a) = a {
                a.IsSuccess(&mut ok)?
            }
            if let Some(web) = &w {
                let _ = favicon(hwnd, id, web);
            }
            state(hwnd, id, w, Some(false), ok.as_bool())
        })),
        &mut token,
    )?;
    web.add_SourceChanged(
        &SourceChangedEventHandler::create(Box::new(move |w, _| state(hwnd, id, w, None, false))),
        &mut token,
    )?;
    web.add_HistoryChanged(
        &HistoryChangedEventHandler::create(Box::new(move |w, _| state(hwnd, id, w, None, false))),
        &mut token,
    )?;
    web.add_DocumentTitleChanged(
        &DocumentTitleChangedEventHandler::create(Box::new(move |w, _| {
            state(hwnd, id, w, None, false)
        })),
        &mut token,
    )?;
    web.add_WindowCloseRequested(
        &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
            enqueue(hwnd, Event::Notify(json!({"event":"close","id":id})));
            Ok(())
        })),
        &mut token,
    )?;
    web.add_NewWindowRequested(
        &NewWindowRequestedEventHandler::create(Box::new(move |_, a| {
            if let Some(a) = a {
                a.SetHandled(true)?;
                let mut p = PWSTR::null();
                a.Uri(&mut p)?;
                let url = take_pwstr(p);
                let mut user = BOOL::default();
                a.IsUserInitiated(&mut user)?;
                if user.as_bool() && is_web(&url) {
                    let background =
                        GetKeyState(VK_CONTROL.0 as i32) < 0 && GetKeyState(VK_SHIFT.0 as i32) >= 0;
                    enqueue(
                        hwnd,
                        Event::Notify(json!({"event":"new","url":url,"background":background})),
                    )
                }
            }
            Ok(())
        })),
        &mut token,
    )?;
    Ok(())
}

fn shortcut(key: u32, ctrl: bool, shift: bool, alt: bool) -> Option<&'static str> {
    match (ctrl, shift, alt, key) {
        (true, false, false, 0x31..=0x39) => {
            Some(["1", "2", "3", "4", "5", "6", "7", "8", "9"][(key - 0x31) as usize])
        }
        (true, true, false, 0x4e) => Some("private"),
        (true, false, false, 0x54) => Some("new"),
        (true, true, false, 0x54) => Some("restore"),
        (true, false, false, 0x57 | 0x73) => Some("close"),
        (true, false, false, 0x4c | 0x4b) => Some("focus"),
        (true, false, false, 0x52) | (false, false, false, 0x74) => Some("reload"),
        (true, false, false, 0x44) => Some("star"),
        (true, false, false, 0x4a) => Some("downloads"),
        (true, false, false, 0x48) => Some("history"),
        (true, true, false, 0x4f) => Some("bookmarks"),
        (true, false, false, 9) => Some("next"),
        (true, true, false, 9) => Some("prev"),
        (false, false, true, 0x25) => Some("back"),
        (false, false, true, 0x27) => Some("forward"),
        (false, false, true, 0x24) => Some("home"),
        _ => None,
    }
}
unsafe fn keys(hwnd: HWND, ctrl: &ICoreWebView2Controller) -> Result<()> {
    let mut token = 0;
    ctrl.add_AcceleratorKeyPressed(
        &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
            if let Some(a) = args {
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                a.KeyEventKind(&mut kind)?;
                if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                    || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                {
                    let mut key = 0;
                    a.VirtualKey(&mut key)?;
                    let held = |k: VIRTUAL_KEY| GetKeyState(k.0 as i32) < 0;
                    if let Some(cmd) =
                        shortcut(key, held(VK_CONTROL), held(VK_SHIFT), held(VK_MENU))
                    {
                        a.SetHandled(true)?;
                        enqueue(hwnd, Event::Notify(json!({"event":"key","cmd":cmd})));
                    }
                }
            }
            Ok(())
        })),
        &mut token,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn web_only() {
        assert!(is_web("https://example.org/path?q=test"));
        assert!(is_web("http://localhost:8000"));
        for input in [
            "file:///local",
            "javascript:alert(1)",
            "data:text/html,hi",
            "about:blank",
            "https://example.org\0x",
        ] {
            assert!(!is_web(input))
        }
    }
    #[test]
    fn shortcuts_are_distinct() {
        assert_eq!(shortcut(0x4e, true, true, false), Some("private"));
        assert_eq!(shortcut(0x4e, true, false, false), None);
        assert_eq!(shortcut(0x54, true, false, false), Some("new"));
        assert_eq!(shortcut(0x54, true, true, false), Some("restore"));
        assert_eq!(shortcut(0x54, false, false, false), None);
        assert_eq!(shortcut(0x25, false, false, true), Some("back"));
        assert_eq!(shortcut(0x25, false, false, false), None);
    }
}
unsafe fn favicon(hwnd: HWND, id: Id, web: &ICoreWebView2) -> Result<()> {
    use base64::Engine;
    let mut p = PWSTR::null();
    web.Source(&mut p)?;
    let url = take_pwstr(p);
    web.cast::<ICoreWebView2_15>()?.GetFavicon(
        COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
        &GetFaviconCompletedHandler::create(Box::new(move |status, stream| {
            if let (Ok(()), Some(stream)) = (status, stream) {
                let mut buf = vec![0u8; 65537];
                let mut n = 0;
                if stream
                    .Read(buf.as_mut_ptr().cast(), 65537, Some(&mut n))
                    .is_ok()
                    && (8..=65536).contains(&n)
                {
                    let icon = format!(
                        "data:image/png;base64,{}",
                        base64::engine::general_purpose::STANDARD.encode(&buf[..n as usize])
                    );
                    enqueue(
                        hwnd,
                        Event::Notify(json!({"event":"favicon","id":id,"url":url,"icon":icon})),
                    );
                }
            }
            Ok(())
        })),
    )
}
