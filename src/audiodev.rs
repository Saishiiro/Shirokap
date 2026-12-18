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

/// Empêche Windows de baisser (ou couper) les autres sons quand l'enregistreur ouvre le micro : Windows
/// prend un micro ouvert pour un appel (« activité de communication ») et atténue tout le reste, y
/// compris le son du PC enregistré et les vidéos lues pendant ce temps. Fait pour la session audio de
/// ce processus sur le micro `dev` (« default » : ceux de Windows), avant que le micro soit ouvert.
pub fn no_ducking(dev: &str) {
    let dev = dev.to_string();
    let _ = std::thread::spawn(move || unsafe { opt_out(&dev) }).join();
}

unsafe fn opt_out(dev: &str) -> windows::core::Result<()> {
    use windows::{
        core::{Interface, HSTRING},
        Win32::Media::Audio::{eCommunications, eConsole, IAudioSessionControl2, IAudioSessionManager},
    };
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let devs = if dev == "default" || dev.is_empty() {
        [eConsole, eCommunications].iter().filter_map(|r| en.GetDefaultAudioEndpoint(eCapture, *r).ok()).collect::<Vec<_>>()
    } else {
        en.GetDevice(&HSTRING::from(dev)).into_iter().collect()
    };
    for d in devs {
        let mgr: IAudioSessionManager = d.Activate(CLSCTX_ALL, None)?;
        let ctl: IAudioSessionControl2 = mgr.GetAudioSessionControl(None, 0)?.cast()?;
        ctl.SetDuckingPreference(true)?;
        // la session doit vivre jusqu'à l'ouverture du micro par OBS (qui la rejoint) : gardée
        std::mem::forget(ctl);
    }
    Ok(())
}
