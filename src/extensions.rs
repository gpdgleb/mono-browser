use crate::{engine::Event, enqueue};
use base64::Engine;
use serde_json::{json, Value};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    core::{w, Interface, Result, BOOL, HSTRING, PWSTR},
    Win32::{
        Foundation::*,
        UI::{Controls::Dialogs::*, WindowsAndMessaging::*},
    },
};

fn emit(h: HWND, v: Value) {
    enqueue(h, Event::Notify(v))
}
fn finish(h: HWND, ok: bool) {
    emit(h, json!({"event":"extDone","ok":ok}));
}
// Only temporary directories created here belong to Mono. A selected folder is never removed.
pub(crate) struct Package(Option<PathBuf>);
impl Drop for Package {
    fn drop(&mut self) {
        if let Some(dir) = self.0.take() {
            let _ = fs::remove_dir_all(dir);
        }
    }
}
fn unpack(source: &Path, root: &Path) -> io::Result<(PathBuf, Package)> {
    if source.file_name().is_some_and(|s| s == "manifest.json") {
        return Ok((source.parent().unwrap().to_owned(), Package(None)));
    }
    let bad = || io::Error::from(io::ErrorKind::InvalidData);
    let file = fs::File::open(source)?;
    if file.metadata()?.len() > 32 << 20 {
        return Err(bad());
    }
    extract(file, root, false)
}
fn extract(file: impl Read + io::Seek, root: &Path, store: bool) -> io::Result<(PathBuf, Package)> {
    let bad = || io::Error::from(io::ErrorKind::InvalidData);
    let mut zip = zip::ZipArchive::new(file)?;
    if zip.len() > 4096 {
        return Err(bad());
    }
    fs::create_dir_all(root)?;
    let dir = root.join(format!(
        "pkg-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    fs::create_dir(&dir)?;
    let package = Package(Some(dir.clone()));
    let mut left = if store { 512u64 << 20 } else { 64u64 << 20 };
    let mut manifests = Vec::new();
    for i in 0..zip.len() {
        let entry = zip.by_index(i)?;
        let name = entry.enclosed_name().ok_or_else(bad)?;
        if entry.is_symlink()
            || entry.name().contains(':')
            || entry
                .name()
                .split(['\\', '/'])
                .any(|p| p.ends_with([' ', '.']))
        {
            return Err(bad());
        }
        if store && name.starts_with("_metadata") {
            continue;
        }
        if entry.is_dir() {
            continue;
        }
        let path = dir.join(name);
        if entry.size() > left {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        fs::create_dir_all(path.parent().unwrap())?;
        let mut out = fs::File::create_new(&path)?;
        let n = io::copy(&mut entry.take(left + 1), &mut out)?;
        left = left.checked_sub(n).ok_or(io::ErrorKind::FileTooLarge)?;
        if path.file_name().is_some_and(|n| n == "manifest.json") {
            manifests.push(path)
        }
    }
    let manifest = manifests
        .iter()
        .min_by_key(|p| p.components().count())
        .ok_or_else(bad)?;
    Ok((manifest.parent().unwrap().to_owned(), package))
}
fn metadata(dir: &Path) -> io::Result<Value> {
    let mut raw = Vec::new();
    fs::File::open(dir.join("manifest.json"))?
        .take(512 * 1024)
        .read_to_end(&mut raw)?;
    let m: Value = serde_json::from_slice(&raw)?;
    let a = &m["action"];
    let icons = if a["default_icon"].is_null() {
        &m["icons"]
    } else {
        &a["default_icon"]
    };
    let mut icon = String::new();
    let file = icons.as_str().or_else(|| {
        ["32", "24", "16", "48", "64", "128"]
            .iter()
            .find_map(|k| icons[*k].as_str())
    });
    if let Some(file) = file {
        let path = Path::new(file);
        if !file.contains(':')
            && path
                .components()
                .all(|p| matches!(p, std::path::Component::Normal(_)))
        {
            if let Ok(f) = fs::File::open(dir.join(path)) {
                let mut data = Vec::new();
                f.take(65537).read_to_end(&mut data)?;
                if data.len() <= 65536 && data.starts_with(b"\x89PNG") {
                    icon = format!(
                        "data:image/png;base64,{}",
                        base64::engine::general_purpose::STANDARD.encode(data)
                    )
                }
            }
        }
    }
    let popup = a["default_popup"]
        .as_str()
        .or_else(|| m["options_ui"]["page"].as_str())
        .or_else(|| m["options_page"].as_str())
        .unwrap_or("");
    Ok(
        json!({"icon":icon,"version":m["version"],"name":m["name"],"popup":popup,"permissions":m["permissions"],"hosts":m["host_permissions"]}),
    )
}
unsafe fn choose(h: HWND) -> Option<PathBuf> {
    let mut buf = [0u16; 32768];
    let mut dlg = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: h,
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrFilter: w!("Расширение Chrome\0manifest.json;*.zip\0\0"),
        lpstrTitle: w!("Выберите ZIP или manifest.json из папки расширения"),
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        ..Default::default()
    };
    if !GetOpenFileNameW(&mut dlg).as_bool() {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(
        &buf[..buf.iter().position(|n| *n == 0)?],
    )))
}
unsafe fn install(
    h: HWND,
    profile: &ICoreWebView2Profile7,
    folder: &Path,
    path: &Path,
    mut meta: Value,
    mut package: Package,
) -> Result<()> {
    let folder = folder.to_owned();
    profile.AddBrowserExtension(
        &HSTRING::from(path.as_os_str()),
        &ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |status, item| {
            let mut ok = false;
            if let (Ok(()), Some(item)) = (status, item) {
                let mut p = PWSTR::null();
                item.Id(&mut p)?;
                let id = take_pwstr(p);
                if let Some(dir) = package.0.take() {
                    meta["package"] = json!(dir.file_name().unwrap().to_string_lossy());
                }
                let _ = fs::write(folder.join(format!("ext-{id}.json")), meta.to_string());
                ok = true;
            }
            finish(h, ok);
            Ok(())
        })),
    )
}
pub unsafe fn command(
    h: HWND,
    web: &ICoreWebView2,
    env: &ICoreWebView2Environment,
    folder: &Path,
    c: &Value,
) -> Result<()> {
    let profile = web
        .cast::<ICoreWebView2_13>()?
        .Profile()?
        .cast::<ICoreWebView2Profile7>()?;
    let action = c["action"].as_str().unwrap_or("").to_owned();
    if action == "install" {
        let Some(source) = choose(h) else {
            return Ok(());
        };
        let (path, package) = unpack(&source, &folder.join("Extensions"))?;
        let meta = metadata(&path)?;
        return confirm(h, &profile, folder, (path, package, meta));
    }
    list(h, &profile, env, folder, c, action)
}

pub type Pending = (PathBuf, Package, Value);
pub fn download(id: &str, root: &Path) -> std::result::Result<Pending, &'static str> {
    let (bytes, key) = crate::store::fetch(id)?;
    let (path, package) =
        extract(io::Cursor::new(bytes), root, true).map_err(|e| match e.kind() {
            io::ErrorKind::FileTooLarge => "После распаковки расширение больше 512 МиБ.",
            io::ErrorKind::StorageFull => "Недостаточно места на диске.",
            _ => "Не удалось распаковать расширение. Проверьте место на диске.",
        })?;
    let invalid = "Не удалось прочитать manifest.json.";
    let file = path.join("manifest.json");
    let mut raw = Vec::new();
    fs::File::open(&file)
        .and_then(|f| f.take(512 * 1024 + 1).read_to_end(&mut raw))
        .map_err(|_| invalid)?;
    if raw.len() > 512 * 1024 {
        return Err(invalid);
    }
    let mut m: Value = serde_json::from_slice(&raw).map_err(|_| invalid)?;
    if !m.is_object() || m["manifest_version"] != 3 {
        return Err("Требуется расширение Manifest V3.");
    }
    m["key"] = json!(key);
    fs::write(file, serde_json::to_vec(&m).map_err(|_| invalid)?)
        .map_err(|_| "Не удалось сохранить manifest.json.")?;
    let mut meta = metadata(&path).map_err(|_| invalid)?;
    meta["store"] = json!(id);
    meta["matches"] = json!(m["content_scripts"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| &s["matches"])
        .collect::<Vec<_>>());
    Ok((path, package, meta))
}
pub unsafe fn from_store(
    h: HWND,
    web: &ICoreWebView2,
    folder: &Path,
    ready: Pending,
) -> Result<()> {
    let profile = web
        .cast::<ICoreWebView2_13>()?
        .Profile()?
        .cast::<ICoreWebView2Profile7>()?;
    confirm(h, &profile, folder, ready)
}
unsafe fn confirm(
    h: HWND,
    profile: &ICoreWebView2Profile7,
    folder: &Path,
    (path, package, meta): Pending,
) -> Result<()> {
    fn describe(v: &Value) -> String {
        let text = v
            .to_string()
            .replace(['[', ']', '"'], "")
            .replace(',', ", ");
        if text.is_empty() || v.is_null() {
            return "нет".into();
        }
        if text.chars().count() > 320 {
            format!("{}…", text.chars().take(320).collect::<String>())
        } else {
            text
        }
    }
    let source = if meta["store"].is_string() {
        "Chrome Web Store"
    } else {
        "Локальный файл"
    };
    let text=format!("Установить {} {}?\n{}\n\nРазрешения: {}\nСайты: {}\nСкрипты на страницах: {}\n\nРасширение может читать и изменять страницы. Устанавливайте только из доверенного источника.",describe(&meta["name"]),describe(&meta["version"]),source,describe(&meta["permissions"]),describe(&meta["hosts"]),describe(&meta["matches"]));
    if MessageBoxW(
        Some(h),
        &HSTRING::from(text),
        w!("Mono · Расширения"),
        MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
    ) == IDYES
    {
        install(h, profile, folder, &path, meta, package)?;
    } else {
        emit(h, json!({"event":"storeCancel"}));
    }
    Ok(())
}
unsafe fn list(
    h: HWND,
    profile: &ICoreWebView2Profile7,
    env: &ICoreWebView2Environment,
    folder: &Path,
    c: &Value,
    action: String,
) -> Result<()> {
    let folder = folder.to_owned();
    let target = c["ext"].as_str().unwrap_or("").to_owned();
    if action == "memory" {
        return memory(h, env);
    }
    profile.GetBrowserExtensions(&ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |status,list|{
        let (Ok(()),Some(list))=(status,list) else{finish(h,false);return Ok(())};
        let mut count=0; list.Count(&mut count)?;
        let mut items=Vec::new();
        for i in 0..count{
            let item=list.GetValueAtIndex(i)?;
            let mut p=PWSTR::null();item.Id(&mut p)?;
            let id=take_pwstr(p);
            let file=folder.join(format!("ext-{id}.json"));
            if target==id && action=="remove"{
                let root=folder.join("Extensions");
                return item.Remove(&BrowserExtensionRemoveCompletedHandler::create(Box::new(move|s|{
                    if s.is_ok(){
                        let meta:Value=fs::read(&file).ok().and_then(|v|serde_json::from_slice(&v).ok()).unwrap_or_default();
                        if let Some(name)=meta["package"].as_str(){
                            if name.strip_prefix("pkg-").is_some_and(|v| v.parse::<u128>().is_ok()){
                                drop(Package(Some(root.join(name))));
                            }
                        }
                        let _=fs::remove_file(file);
                    }
                    finish(h,s.is_ok());Ok(())
                })))
            }
            if target==id && matches!(action.as_str(),"on"|"off"){
                return item.Enable(action=="on",&BrowserExtensionEnableCompletedHandler::create(Box::new(move|s|{finish(h,s.is_ok());Ok(())})))
            }
            item.Name(&mut p)?;let name=take_pwstr(p);
            let mut enabled=BOOL::default();item.IsEnabled(&mut enabled)?;
            let meta:Value=fs::read(file).ok().and_then(|v|serde_json::from_slice(&v).ok()).unwrap_or_default();
            items.push(json!({"id":id,"name":name,"enabled":enabled.as_bool(),"icon":meta["icon"],"version":meta["version"],"popup":meta["popup"]}));
        }
        emit(h,json!({"event":"extensions","items":items}));
        Ok(())
    })))
}
unsafe fn memory(h: HWND, env: &ICoreWebView2Environment) -> Result<()> {
    use windows::Win32::System::{ProcessStatus::*, Threading::*};
    env.cast::<ICoreWebView2Environment13>()?
        .GetProcessExtendedInfos(&GetProcessExtendedInfosCompletedHandler::create(Box::new(
            move |status, list| {
                status?;
                let mut totals = std::collections::HashMap::<String, usize>::new();
                if let Some(list) = list {
                    let mut count = 0;
                    list.Count(&mut count)?;
                    for i in 0..count {
                        let item = list.GetValueAtIndex(i)?;
                        let Ok(frames) = item.AssociatedFrameInfos() else {
                            continue;
                        };
                        let iter = frames.GetIterator()?;
                        let mut more = BOOL::default();
                        iter.HasCurrent(&mut more)?;
                        let mut owner = None;
                        while more.as_bool() {
                            let mut p = PWSTR::null();
                            iter.GetCurrent()?.Source(&mut p)?;
                            let url = take_pwstr(p);
                            let Some(id) = url
                                .strip_prefix("chrome-extension://")
                                .and_then(|s| s.split('/').next())
                            else {
                                owner = None;
                                break;
                            };
                            if owner.as_deref().is_some_and(|s| s != id) {
                                owner = None;
                                break;
                            }
                            owner = Some(id.to_owned());
                            iter.MoveNext(&mut more)?;
                        }
                        if let Some(id) = owner {
                            let mut pid = 0;
                            item.ProcessInfo()?.ProcessId(&mut pid)?;
                            if let Ok(proc) = OpenProcess(
                                PROCESS_QUERY_INFORMATION | PROCESS_VM_READ,
                                false,
                                pid as u32,
                            ) {
                                let mut info = PROCESS_MEMORY_COUNTERS::default();
                                if GetProcessMemoryInfo(
                                    proc,
                                    &mut info,
                                    std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                                )
                                .is_ok()
                                {
                                    *totals.entry(id).or_default() += info.WorkingSetSize;
                                }
                                let _ = CloseHandle(proc);
                            }
                        }
                    }
                }
                emit(h, json!({"event":"extMemory","totals":totals}));
                Ok(())
            },
        )))
}
