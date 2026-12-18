//! Appareils de son de Windows : la liste des micros branchés (Paramètres > Vidéo > Son).

use windows::Win32::{
    Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
    Media::Audio::{eCapture, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE},
    System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ},
};

/// Les micros branchés : identifiant (celui qu'utilise OBS) et nom affiché par Windows. Lu dans un fil
/// à part (COM ne s'initialise pas sur le fil de l'interface).
pub fn mics() -> Vec<(String, String)> {
    std::thread::spawn(|| unsafe { list() }.unwrap_or_default()).join().unwrap_or_default()
}

unsafe fn list() -> windows::core::Result<Vec<(String, String)>> {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let all = en.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
    let mut out = Vec::new();
    for i in 0..all.GetCount()? {
        let d = all.Item(i)?;
        let id = d.GetId()?;
        let id_s = id.to_string().unwrap_or_default();
        CoTaskMemFree(Some(id.0 as _));
        let name = d.OpenPropertyStore(STGM_READ).and_then(|p| p.GetValue(&PKEY_Device_FriendlyName)).map(|v| v.to_string()).unwrap_or_default();
        if !id_s.is_empty() {
            out.push((id_s, if name.is_empty() { "?".into() } else { name }));
        }
    }
    Ok(out)
}
