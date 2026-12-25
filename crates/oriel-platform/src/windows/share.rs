//! Offering files to other people, through the window that the system has for that.
//! Devices nearby are in it too.

use super::com::Com;
use crate::{Message, Proxy};
use std::{
    path::Path,
    sync::{Arc, Mutex, PoisonError},
    thread,
};
use windows::{
    ApplicationModel::DataTransfer::{
        DataPackage, DataRequest, DataRequestedEventArgs, DataTransferManager,
    },
    Foundation::TypedEventHandler,
    Storage::{IStorageItem, StorageFile, StorageFolder},
    Win32::{
        Foundation::HWND, System::Com::COINIT_MULTITHREADED, UI::Shell::IDataTransferManagerInterop,
    },
    core::{HSTRING, Interface, Ref, Result, factory},
};
use windows_collections::IIterable;

pub(crate) struct Share {
    window: HWND,
    /// What is offered.
    files: Arc<Mutex<Vec<String>>>,
    /// Asks for the files, once there were any.
    manager: Option<DataTransferManager>,
    proxy: Proxy,
}

impl Share {
    pub fn new(window: HWND, proxy: Proxy) -> Self {
        Self {
            window,
            files: Arc::default(),
            manager: None,
            proxy,
        }
    }

    /// Lets the person choose who gets these files.
    pub fn offer(&mut self, paths: &[String]) {
        if paths.is_empty() {
            return;
        }
        *self.files.lock().unwrap_or_else(PoisonError::into_inner) = paths.to_vec();
        if let Err(error) = self.show() {
            eprintln!("oriel: cannot share this: {}", error.message());
        }
    }

    fn show(&mut self) -> Result<()> {
        let system = factory::<DataTransferManager, IDataTransferManagerInterop>()?;
        if self.manager.is_none() {
            let manager: DataTransferManager = unsafe { system.GetForWindow(self.window) }?;
            let (files, proxy) = (self.files.clone(), self.proxy.clone());
            let handler = move |_: Ref<_>, asked: Ref<DataRequestedEventArgs>| {
                let files = files.lock().unwrap_or_else(PoisonError::into_inner);
                answer(&asked.ok()?.Request()?, files.clone(), proxy.clone())
            };
            manager.DataRequested(&TypedEventHandler::new(handler))?;
            self.manager = Some(manager);
        }
        unsafe { system.ShowShareUIForWindow(self.window) }
    }
}

/// Says what is shared. The files themselves follow a moment later, since the
/// system has to look at each of them.
fn answer(request: &DataRequest, files: Vec<String>, proxy: Proxy) -> Result<()> {
    let data = request.Data()?;
    let taken = files.clone();
    let sent = TypedEventHandler::new(move |_, _| {
        proxy.send(Message::Taken(taken.clone()));
        Ok(())
    });
    // Old systems do not tell.
    data.ShareCompleted(&sent).ok();
    // Without a title, nothing is shown at all.
    data.Properties()?.SetTitle(&title(&files).into())?;
    let wait = request.GetDeferral()?;
    let work = move || {
        let _com = Com::start(COINIT_MULTITHREADED);
        if let Err(error) = fill(&data, &files) {
            eprintln!("oriel: cannot share this: {}", error.message());
        }
        wait.Complete().ok();
    };
    thread::Builder::new().name("share".into()).spawn(work).ok();
    Ok(())
}

/// What people read above the files.
fn title(files: &[String]) -> String {
    let [file] = files else {
        return format!("{} files", files.len());
    };
    let name = Path::new(file).file_name().unwrap_or(file.as_ref());
    name.to_string_lossy().into_owned()
}

fn fill(data: &DataPackage, files: &[String]) -> Result<()> {
    let items: Result<Vec<_>> = files.iter().map(|file| item(file).map(Some)).collect();
    data.SetStorageItemsReadOnly(&IIterable::from(items?))
}

fn item(path: &str) -> Result<IStorageItem> {
    let name = HSTRING::from(path);
    if Path::new(path).is_dir() {
        StorageFolder::GetFolderFromPathAsync(&name)?.join()?.cast()
    } else {
        StorageFile::GetFileFromPathAsync(&name)?.join()?.cast()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_offered_with_a_title() {
        assert_eq!(title(&[r"C:\Some folder\letter.txt".into()]), "letter.txt");
        assert_eq!(title(&[r"C:\a".into(), r"C:\b".into()]), "2 files");
    }

    #[test]
    fn files_and_folders_can_be_shared() {
        let _com = Com::start(COINIT_MULTITHREADED);
        let windows = std::env::var("SystemRoot").unwrap();
        let file = format!(r"{windows}\explorer.exe");
        let data = DataPackage::new().unwrap();
        fill(&data, &[windows, file.clone()]).unwrap();
        let items = data.GetView().unwrap().GetStorageItemsAsync().unwrap();
        let items = items.join().unwrap();
        assert_eq!(items.Size().unwrap(), 2);
        let path = items.GetAt(1).unwrap().Path().unwrap().to_string();
        assert!(path.eq_ignore_ascii_case(&file), "{path}");
        assert!(fill(&data, &[r"C:\Nowhere\nothing.txt".into()]).is_err());
    }
}
