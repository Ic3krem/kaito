//! Files dragged from Explorer onto the island (OLE IDropTarget). Only file paths are read (CF_HDROP);
//! the files themselves are never opened, copied or moved.
use super::{with, App};
use crate::ink::State;
use std::path::PathBuf;
use windows::{
    core::{implement, Ref, Result},
    Win32::{
        Foundation::{HWND, POINTL},
        System::{
            Com::{IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL},
            Ole::{IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop, ReleaseStgMedium, CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE},
            SystemServices::MODIFIERKEYS_FLAGS,
        },
        UI::Shell::{DragQueryFileW, HDROP},
    },
};

/// Make `hwnd` accept dropped files. Needs OLE on this (UI) thread.
pub fn register(hwnd: HWND) {
    unsafe {
        let _ = OleInitialize(None);
        let t: IDropTarget = Target.into();
        if let Err(e) = RegisterDragDrop(hwnd, &t) { eprintln!("drop target: {e}"); }
    }
}

#[implement(IDropTarget)]
struct Target;

fn files_format() -> FORMATETC {
    FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
}

fn has_files(data: Option<&IDataObject>) -> bool {
    data.is_some_and(|d| unsafe { d.QueryGetData(&files_format()) }.is_ok())
}

/// Paths in the drag (empty when it carries no files, e.g. text from a browser).
fn paths(data: &IDataObject) -> Vec<PathBuf> {
    let Ok(mut m) = (unsafe { data.GetData(&files_format()) }) else { return Vec::new() };
    let drop = HDROP(unsafe { m.u.hGlobal.0 });
    let n = unsafe { DragQueryFileW(drop, u32::MAX, None) };
    let out = (0..n).filter_map(|i| {
        let len = unsafe { DragQueryFileW(drop, i, None) } as usize;
        let mut buf = vec![0u16; len + 1];
        let got = unsafe { DragQueryFileW(drop, i, Some(&mut buf)) } as usize;
        (got > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..got])))
    }).collect();
    unsafe { ReleaseStgMedium(&mut m); }
    out
}

fn stage(a: &App, pt: &POINTL) -> (f32, f32) {
    ((pt.x - a.display.origin.0) as f32 / a.display.scale, (pt.y - a.display.origin.1) as f32 / a.display.scale)
}

fn refresh(a: &mut App) { a.relayout(); a.schedule(); a.redraw(); }

fn set_effect(e: *mut DROPEFFECT, v: DROPEFFECT) { if !e.is_null() { unsafe { *e = v; } } }

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        if !has_files(data.as_ref()) { set_effect(effect, DROPEFFECT_NONE); return Ok(()); }
        let ok = with(|a| {
            let now = a.now();
            if !a.island.drag_enter() { return false; }
            if a.notch.state() != State::Open { a.notch.set(State::Open, now); a.island.on_open(); }
            refresh(a);
            true
        }).unwrap_or(false);
        set_effect(effect, if ok { DROPEFFECT_COPY } else { DROPEFFECT_NONE });
        Ok(())
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let z = with(|a| {
            let before = a.island.hot;
            let (x, y) = stage(a, pt);
            let z = a.island.drag_over(x, y);
            if z != before { a.redraw(); }
            a.island.s.dropping.then_some(z).flatten()
        }).flatten();
        set_effect(effect, if z.is_some() { DROPEFFECT_COPY } else { DROPEFFECT_NONE });
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        with(|a| { a.island.drag_leave(); refresh(a); });
        Ok(())
    }

    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let files = data.as_ref().map(paths).unwrap_or_default();
        let dropped = with(|a| {
            let now = a.now();
            let (x, y) = stage(a, pt);
            let z = a.island.drag_over(x, y);
            match z {
                Some(z) if !files.is_empty() => a.island.drop_files(z, files, now),
                _ => a.island.drag_leave(),
            }
            refresh(a);
            z.is_some()
        }).unwrap_or(false);
        set_effect(effect, if dropped { DROPEFFECT_COPY } else { DROPEFFECT_NONE });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::{core::{HSTRING, Interface}, Win32::{System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED}, UI::Shell::{Common::ITEMIDLIST, ILFindLastID, SHCreateDataObject, SHParseDisplayName}}};

    /// The same data object Explorer hands over (Shell items → CF_HDROP): paths come back whole, spaces and all.
    #[test]
    fn reads_paths_from_shell_data_object() {
        let dir = std::env::temp_dir().join(format!("kaito drop {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let files = [dir.join("Q4 report.pdf"), dir.join("notes ü.txt")];
        for f in &files { std::fs::write(f, b"x").unwrap(); }
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let pidl = |p: &std::path::Path| {
                let mut out: *mut ITEMIDLIST = std::ptr::null_mut();
                SHParseDisplayName(&HSTRING::from(p.as_os_str()), None, &mut out, 0, None).unwrap();
                out
            };
            let folder = pidl(&dir);
            let full: Vec<_> = files.iter().map(|f| pidl(f)).collect();
            let children: Vec<*const ITEMIDLIST> = full.iter().map(|p| ILFindLastID(*p) as *const _).collect();
            let data: IDataObject = SHCreateDataObject(Some(folder), Some(&children), None).unwrap();
            assert!(has_files(Some(&data)));
            // the shell answers with long names; %TEMP% may hold a short one (RUNNER~1)
            let long = |v: &[std::path::PathBuf]| v.iter().map(|p| p.canonicalize().unwrap()).collect::<Vec<_>>();
            assert_eq!(long(&paths(&data)), long(&files));
            let _ = data.as_raw();
            for p in full.into_iter().chain([folder]) { CoTaskMemFree(Some(p as _)); }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
