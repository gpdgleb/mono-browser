//! One-shot working set reduction, limited to a renderer exclusively hosting
//! a confirmed sleeping view. Never target a browser, GPU or shared renderer.
use crate::{engine::Event, enqueue};
use std::collections::HashMap;
use webview2_com::{GetProcessExtendedInfosCompletedHandler, Microsoft::Web::WebView2::Win32::*};
use windows::{
    core::{Interface, Result, BOOL},
    Win32::{
        Foundation::*,
        System::{ProcessStatus::EmptyWorkingSet, Threading::*},
    },
};

pub type Candidates = HashMap<u32, u64>;

pub unsafe fn snapshot(env: &ICoreWebView2Environment, hwnd: HWND, ids: Candidates) -> Result<()> {
    let before = std::time::SystemTime::now();
    env.cast::<ICoreWebView2Environment13>()?
        .GetProcessExtendedInfos(&GetProcessExtendedInfosCompletedHandler::create(Box::new(
            move |hr, list| {
                if let (Ok(()), Some(list)) = (hr, list) {
                    enqueue(hwnd, Event::Renderers(list, ids, before))
                }
                Ok(())
            },
        )))
}

fn exclusive(frames: &[u32], candidates: &Candidates) -> Option<u64> {
    let first = *frames.first()?;
    if frames.iter().all(|f| *f == first) {
        candidates.get(&first).copied()
    } else {
        None
    }
}

unsafe fn main_frame(frame: ICoreWebView2FrameInfo) -> Result<u32> {
    let mut info = frame.cast::<ICoreWebView2FrameInfo2>()?;
    for _ in 0..64 {
        let mut kind = COREWEBVIEW2_FRAME_KIND_UNKNOWN;
        info.FrameKind(&mut kind)?;
        if kind == COREWEBVIEW2_FRAME_KIND_MAIN_FRAME {
            let mut frame_id = 0;
            info.FrameId(&mut frame_id)?;
            return Ok(frame_id);
        }
        info = info.ParentFrameInfo()?.cast()?;
    }
    Err(E_FAIL.into())
}

unsafe fn inspect(
    item: ICoreWebView2ProcessExtendedInfo,
    ids: &Candidates,
) -> Result<Option<(u64, u32)>> {
    let process = item.ProcessInfo()?;
    let mut kind = COREWEBVIEW2_PROCESS_KIND_BROWSER;
    process.Kind(&mut kind)?;
    if kind != COREWEBVIEW2_PROCESS_KIND_RENDERER {
        return Ok(None);
    }
    let iter = item.AssociatedFrameInfos()?.GetIterator()?;
    let mut more = BOOL::default();
    iter.HasCurrent(&mut more)?;
    let mut frames = Vec::new();
    while more.as_bool() {
        frames.push(main_frame(iter.GetCurrent()?)?);
        iter.MoveNext(&mut more)?;
    }
    let mut pid = 0;
    process.ProcessId(&mut pid)?;
    Ok(exclusive(&frames, ids).map(|id| (id, pid as u32)))
}

pub unsafe fn reduce(
    list: ICoreWebView2ProcessExtendedInfoCollection,
    ids: &Candidates,
    before: std::time::SystemTime,
) {
    if ids.is_empty() || !before.elapsed().is_ok_and(|t| t.as_secs() < 2) {
        return;
    }
    let mut count = 0;
    if list.Count(&mut count).is_err() {
        return;
    }
    for i in 0..count {
        let Ok(Some((_, pid))) = list.GetValueAtIndex(i).and_then(|item| inspect(item, ids)) else {
            continue;
        };
        let Ok(handle) = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA,
            false,
            pid,
        ) else {
            continue;
        };
        let mut created = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        if GetProcessTimes(handle, &mut created, &mut exit, &mut kernel, &mut user).is_ok() {
            // Guard against recycled process IDs between the WebView2 snapshot and OpenProcess.
            let ticks =
                (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
            let epoch = 116444736000000000u64;
            if ticks > epoch
                && before
                    .duration_since(std::time::UNIX_EPOCH)
                    .is_ok_and(|t| t.as_nanos() / 100 >= (ticks - epoch) as u128)
            {
                let _ = EmptyWorkingSet(handle);
            }
        }
        let _ = CloseHandle(handle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skip_unknown_or_shared_renderers() {
        let ids = Candidates::from([(7, 1), (12, 2)]);
        assert_eq!(exclusive(&[], &ids), None);
        assert_eq!(exclusive(&[8], &ids), None);
        assert_eq!(exclusive(&[7, 8], &ids), None);
        assert_eq!(exclusive(&[7, 12], &ids), None);
        assert_eq!(exclusive(&[7, 7], &ids), Some(1));
    }
}
