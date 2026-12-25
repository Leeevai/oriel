//! Files that are dropped on the window.

use super::{clipboard, drag};
use crate::runtime::with;
use oriel_ui::Event;
use std::{cell::Cell, ptr};
use windows::{
    Win32::{
        Foundation::{HWND, POINT, POINTL, S_OK},
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, CoCreateInstance, DVASPECT_CONTENT, FORMATETC, IDataObject,
                TYMED_HGLOBAL,
            },
            Ole::{
                CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE,
                IDropTarget, IDropTarget_Impl, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
            },
            SystemServices::MODIFIERKEYS_FLAGS,
        },
        UI::Shell::{CLSID_DragDropHelper, HDROP, IDropTargetHelper},
    },
    core::{Ref, Result, implement},
};

/// How files come, among everything that can be dragged.
const FILES: FORMATETC = FORMATETC {
    cfFormat: CF_HDROP.0,
    ptd: ptr::null_mut(),
    dwAspect: DVASPECT_CONTENT.0,
    lindex: -1,
    tymed: TYMED_HGLOBAL.0 as u32,
};

/// Lets people drop files on a window.
pub(crate) fn allow(window: HWND) -> Result<()> {
    let helper = CLSID_DragDropHelper;
    let target = Target {
        window,
        helper: unsafe { CoCreateInstance(&helper, None, CLSCTX_INPROC_SERVER) }.ok(),
        files: Cell::new(false),
    };
    unsafe { RegisterDragDrop(window, &IDropTarget::from(target)) }
}

/// The window is about to go.
pub(crate) fn forbid(window: HWND) {
    unsafe { RevokeDragDrop(window) }.ok();
}

#[implement(IDropTarget)]
struct Target {
    window: HWND,
    /// Shows a picture of what is dragged above the window too.
    helper: Option<IDropTargetHelper>,
    /// Whether what is over the window now are files.
    files: Cell<bool>,
}

impl Target {
    /// Says what a drop would do, and tells the panel where the files are.
    fn over(&self, at: POINT, effect: *mut DROPEFFECT) -> DROPEFFECT {
        let allowed = unsafe { *effect };
        let answer = if self.files.get() {
            // The files stay where they are.
            [DROPEFFECT_COPY, DROPEFFECT_LINK]
                .into_iter()
                .find(|kind| allowed.contains(*kind))
                .unwrap_or(DROPEFFECT_NONE)
        } else {
            DROPEFFECT_NONE
        };
        unsafe { *effect = answer };
        if self.files.get() {
            with(move |runtime| {
                if let Some(at) = runtime.host.locate(at) {
                    runtime.event(Event::FilesOver(at));
                }
            });
        }
        answer
    }

    fn gone(&self) {
        if self.files.take() {
            with(|runtime| runtime.event(Event::FilesLeft));
        }
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _held: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let data = data.ok()?;
        self.files.set(unsafe { data.QueryGetData(&FILES) } == S_OK);
        let at = POINT { x: at.x, y: at.y };
        let answer = self.over(at, effect);
        if let Some(helper) = &self.helper {
            unsafe { helper.DragEnter(self.window, data, &at, answer) }.ok();
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _held: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let at = POINT { x: at.x, y: at.y };
        let answer = self.over(at, effect);
        if let Some(helper) = &self.helper {
            unsafe { helper.DragOver(&at, answer) }.ok();
        }
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        if let Some(helper) = &self.helper {
            unsafe { helper.DragLeave() }.ok();
        }
        self.gone();
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _held: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        drag::came_back();
        let data = data.ok()?;
        let at = POINT { x: at.x, y: at.y };
        let answer = self.over(at, effect);
        if let Some(helper) = &self.helper {
            unsafe { helper.Drop(data, &at, answer) }.ok();
        }
        match files(data) {
            Some(files) if answer != DROPEFFECT_NONE => {
                self.files.set(false);
                with(move |runtime| runtime.event(Event::FilesDropped(files)));
            }
            _ => self.gone(),
        }
        Ok(())
    }
}

/// The files among what is dragged.
pub(crate) fn files(data: &IDataObject) -> Option<Vec<String>> {
    unsafe {
        let mut medium = data.GetData(&FILES).ok()?;
        let paths = clipboard::paths(HDROP(medium.u.hGlobal.0));
        ReleaseStgMedium(&mut medium);
        Some(paths).filter(|paths| !paths.is_empty())
    }
}
