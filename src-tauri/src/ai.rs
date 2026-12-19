use crate::protocol::{endpoint, send, Request};
use std::{ptr::null_mut, sync::Mutex};
use tauri::{ipc::Channel, State};
use tokio::sync::oneshot;
use windows_sys::Win32::Security::Credentials::*;

pub type Cancel = Mutex<Option<(u32, oneshot::Sender<()>)>>;

// Scope each credential to the exact normalized endpoint. The webview never reads a stored key.
fn target(url: &reqwest::Url) -> Vec<u16> {
    format!("Sumi:{}\0", url).encode_utf16().collect()
}
fn read(url: &reqwest::Url) -> Result<Option<String>, String> {
    let mut p = null_mut();
    unsafe {
        if CredReadW(target(url).as_ptr(), CRED_TYPE_GENERIC, 0, &mut p) == 0 {
            let e = std::io::Error::last_os_error();
            if e.raw_os_error() == Some(1168) {
                return Ok(None);
            }
            return Err(e.to_string());
        }
        if (*p).CredentialBlob.is_null() || (*p).CredentialBlobSize == 0 {
            CredFree(p.cast());
            return Ok(None);
        }
        let data =
            std::slice::from_raw_parts((*p).CredentialBlob, (*p).CredentialBlobSize as usize);
        let key = String::from_utf8(data.to_vec());
        CredFree(p.cast());
        key.map(Some).map_err(|_| "请重新保存密钥".into())
    }
}
#[tauri::command]
pub fn has_key(base: String) -> Result<bool, String> {
    Ok(read(&endpoint(&base)?)?.is_some())
}
#[tauri::command]
pub fn store_key(base: String, mut key: String) -> Result<(), String> {
    let url = endpoint(&base)?;
    let mut name = target(&url);
    if key.len() > 2500 {
        return Err("密钥过长".into());
    }
    let mut user: Vec<u16> = "Sumi\0".encode_utf16().collect();
    let ok = unsafe {
        if key.is_empty() {
            if read(&url)?.is_none() {
                return Ok(());
            }
            CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0)
        } else {
            let cred = CREDENTIALW {
                Type: CRED_TYPE_GENERIC,
                TargetName: name.as_mut_ptr(),
                UserName: user.as_mut_ptr(),
                CredentialBlob: key.as_mut_ptr(),
                CredentialBlobSize: key.len() as u32,
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                ..Default::default()
            };
            CredWriteW(&cred, 0)
        }
    };
    if ok == 0 {
        Err(std::io::Error::last_os_error().to_string())
    } else {
        Ok(())
    }
}

#[tauri::command]
pub fn stop(id: u32, cancel: State<Cancel>) {
    let mut slot = cancel.lock().unwrap();
    if slot.as_ref().is_some_and(|x| x.0 == id) {
        if let Some((_, tx)) = slot.take() {
            let _ = tx.send(());
        }
    }
}
#[tauri::command]
pub async fn chat(
    req: Request,
    events: Channel<String>,
    cancel: State<'_, Cancel>,
) -> Result<String, String> {
    let key = read(&endpoint(&req.base)?)?;
    let (tx, rx) = oneshot::channel();
    let id = req.id;
    *cancel.lock().unwrap() = Some((id, tx));
    let result = tokio::select! { _=rx=>Err("已停止生成".into()), res=send(req,key,|piece|events.send(piece.to_owned()).map_err(|_|"窗口已关闭".to_string()))=>res };
    stop(id, cancel);
    result
}
