use std::{
    ffi::{CStr, OsStr},
    fs::OpenOptions,
    io::{Read, Result as IoResult},
    os::unix::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

use objc2::{
    DeclaredClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained,
    runtime::ProtocolObject,
};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSDragOperation, NSDraggingDestination, NSDraggingInfo, NSEvent,
    NSPasteboardTypeFileURL, NSView,
};
use objc2_foundation::{NSArray, NSObjectProtocol, NSURL};
use serde::Serialize;
use tauri::{AppHandle, Manager, tray::TrayIcon};

use crate::core::error::{AppError, Result};

const MAX_BYTES: u64 = 16 * 1024 * 1024;
const RETAIN_FOR: Duration = Duration::from_secs(120);

#[derive(Clone, Serialize)]
pub struct DroppedInfo {
    id: String,
    name: String,
}

struct DropFile {
    info: DroppedInfo,
    bytes: Vec<u8>,
    received: Instant,
}

#[derive(Default)]
struct PendingDrop(Mutex<Option<DropFile>>);

struct DropViewState {
    app: AppHandle,
    clicks: Retained<NSView>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = DropViewState]
    struct TrayDropView;

    // 上层接收拖拽。将原有点击和菜单行为交还给托盘点击视图。
    impl TrayDropView {
        #[unsafe(method(mouseDown:))]
        fn forward_down(&self, event: &NSEvent) { self.ivars().clicks.mouseDown(event) }
        #[unsafe(method(mouseUp:))]
        fn forward_up(&self, event: &NSEvent) { self.ivars().clicks.mouseUp(event) }
        #[unsafe(method(rightMouseDown:))]
        fn forward_right_down(&self, event: &NSEvent) { self.ivars().clicks.rightMouseDown(event) }
        #[unsafe(method(rightMouseUp:))]
        fn forward_right_up(&self, event: &NSEvent) { self.ivars().clicks.rightMouseUp(event) }
    }

    unsafe impl NSObjectProtocol for TrayDropView {}

    unsafe impl NSDraggingDestination for TrayDropView {
        #[allow(non_snake_case)] // 对应 AppKit 协议的方法名。
        #[unsafe(method(draggingEntered:))]
        fn draggingEntered(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            if sender.draggingSourceOperationMask().contains(NSDragOperation::Copy) && file_path(sender).is_some() {
                NSDragOperation::Copy
            } else {
                NSDragOperation::None
            }
        }

        #[allow(non_snake_case)]
        #[unsafe(method(performDragOperation:))]
        fn performDragOperation(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            if let Some(path) = file_path(sender).filter(|_| sender.draggingSourceOperationMask().contains(NSDragOperation::Copy)) {
                let app = self.ivars().app.clone();
                tauri::async_runtime::spawn_blocking(move || stage(&app, &path));
                true
            } else {
                false
            }
        }
    }
);

fn file_path(sender: &ProtocolObject<dyn NSDraggingInfo>) -> Option<PathBuf> {
    let board = sender.draggingPasteboard();
    let items = board.pasteboardItems()?;
    if items.len() != 1 {
        return None;
    }
    let item = items.firstObject()?;
    let raw = item.stringForType(unsafe { NSPasteboardTypeFileURL })?;
    let url = NSURL::URLWithString(&raw)?;
    if !url.isFileURL()
        || url
            .host()
            .is_some_and(|host| !host.is_empty() && host.to_string() != "localhost")
    {
        return None;
    }
    // URL 存活期间复制文件系统表示；不把原始路径传给前端。
    let path = unsafe { CStr::from_ptr(url.fileSystemRepresentation().as_ptr()) };
    let path = PathBuf::from(OsStr::from_bytes(path.to_bytes()));
    path.is_absolute().then_some(path)
}

pub fn install(app: &tauri::App, tray: &TrayIcon) {
    app.manage(PendingDrop::default());
    let app = app.handle().clone();
    let _ = tray.with_inner_tray_icon(move |native| {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let Some(button) = native.ns_status_item().and_then(|item| item.button(mtm)) else {
            return;
        };
        // tray-icon 0.27 在 NSStatusBarButton 添加自己的点击视图。若结构改变，就保留原生菜单。
        let views = button.subviews();
        if views.len() != 1 {
            return;
        }
        let Some(clicks) = views.firstObject() else {
            return;
        };
        let frame = button.bounds();
        let layer = mtm
            .alloc::<TrayDropView>()
            .set_ivars(DropViewState { app, clicks });
        // AppKit 要求 NSView 子类通过父类的指定初始化器设置 frame。
        let layer: Retained<TrayDropView> =
            unsafe { msg_send![super(layer), initWithFrame: frame] };
        layer.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        layer.registerForDraggedTypes(&NSArray::from_slice(&[unsafe { NSPasteboardTypeFileURL }]));
        button.addSubview(&layer);
    });
}

fn read_file(path: &Path) -> IoResult<DropFile> {
    let name = path
        .file_name()
        .and_then(OsStr::to_str)
        .filter(|name| !name.is_empty() && name.len() <= 255 && !name.chars().any(char::is_control))
        .ok_or(std::io::ErrorKind::InvalidInput)?;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > MAX_BYTES {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    Ok(DropFile {
        info: DroppedInfo {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.into(),
        },
        bytes,
        received: Instant::now(),
    })
}

fn stage(app: &AppHandle, path: &Path) {
    let Some(state) = app.try_state::<PendingDrop>() else {
        return;
    };
    if let Ok(file) = read_file(path) {
        if let Ok(mut pending) = state.0.lock() {
            *pending = Some(file);
        }
        crate::native_desktop::bring_forward(app, "cfdeck-tray-file");
    } else {
        crate::native_desktop::bring_forward(app, "cfdeck-tray-file-rejected");
    }
}

#[tauri::command]
pub fn native_tray_drop_info(app: AppHandle) -> Result<Option<DroppedInfo>> {
    let Some(state) = app.try_state::<PendingDrop>() else {
        return Ok(None);
    };
    let mut pending = state.0.lock().map_err(|_| AppError::internal())?;
    if pending
        .as_ref()
        .is_some_and(|file| file.received.elapsed() >= RETAIN_FOR)
    {
        pending.take();
    }
    Ok(pending.as_ref().map(|file| file.info.clone()))
}

#[tauri::command]
pub fn native_tray_drop_read(app: AppHandle, id: String) -> Result<tauri::ipc::Response> {
    let state = app
        .try_state::<PendingDrop>()
        .ok_or_else(AppError::internal)?;
    let mut pending = state.0.lock().map_err(|_| AppError::internal())?;
    if !pending
        .as_ref()
        .is_some_and(|file| file.info.id == id && file.received.elapsed() < RETAIN_FOR)
    {
        return Err(AppError::new(
            "not_found",
            "This menu bar file is no longer available.",
        ));
    }
    let file = pending.take().ok_or_else(AppError::internal)?;
    Ok(tauri::ipc::Response::new(file.bytes))
}

pub fn expire(app: &AppHandle) {
    if let Some(state) = app.try_state::<PendingDrop>()
        && let Ok(mut pending) = state.0.lock()
        && pending
            .as_ref()
            .is_some_and(|file| file.received.elapsed() >= RETAIN_FOR)
    {
        pending.take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staging_reads_bounded_regular_files_and_rejects_links_or_directories() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("file.png");
        std::fs::write(&path, [1, 2, 3]).unwrap();
        let observed = read_file(&path).unwrap();
        assert_eq!(observed.info.name, "file.png");
        assert_eq!(observed.bytes, [1, 2, 3]);
        let link = root.path().join("link");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert!(read_file(&link).is_err());
        assert!(read_file(root.path()).is_err());
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(MAX_BYTES + 1)
            .unwrap();
        assert!(read_file(&path).is_err());
    }
}
