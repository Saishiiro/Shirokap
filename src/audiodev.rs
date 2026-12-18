//! Appareils de son de Windows : les micros et les sorties branchés (Paramètres > Vidéo > Son), la
//! sortie par défaut, et l'atténuation des autres sons par Windows quand un micro s'ouvre.

use windows::Win32::{
    Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
    Media::Audio::{eCapture, eRender, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE},
    System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ},
};

/// Les micros branchés : identifiant (celui qu'utilise OBS) et nom affiché par Windows. Lu dans un fil
/// à part (COM ne s'initialise pas sur le fil de l'interface).
pub fn mics() -> Vec<(String, String)> {
    std::thread::spawn(|| unsafe { list(eCapture) }.unwrap_or_default()).join().unwrap_or_default()
}

/// La sortie de son par défaut de Windows (celle des jeux et de la musique) : identifiant et nom.
pub fn default_output() -> Option<(String, String)> {
    std::thread::spawn(|| unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let d = en.GetDefaultAudioEndpoint(eRender, windows::Win32::Media::Audio::eConsole).ok()?;
        Some(describe(&d))
    })
    .join()
    .ok()
    .flatten()
}

/// Les sorties de son où un programme a ouvert son son (identifiant, nom, en train de jouer) : un jeu
/// peut jouer sur une autre sortie que celle par défaut (réglage du jeu, ou « Volume des applications et
/// préférences des appareils » de Windows), et l'écoute de la sortie par défaut ne l'entend pas.
pub fn outputs_of(pid: u32) -> Vec<(String, String, bool)> {
    std::thread::spawn(move || unsafe { sessions_of(pid) }.unwrap_or_default()).join().unwrap_or_default()
}

unsafe fn sessions_of(pid: u32) -> windows::core::Result<Vec<(String, String, bool)>> {
    use windows::{
        core::Interface,
        Win32::Media::Audio::{AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2},
    };
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let all = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
    let mut out = Vec::new();
    for i in 0..all.GetCount()? {
        let d = all.Item(i)?;
        let Ok(mgr) = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
        let Ok(list) = mgr.GetSessionEnumerator() else { continue };
        let mut found: Option<bool> = None;
        for k in 0..list.GetCount().unwrap_or(0) {
            let Ok(ctl) = list.GetSession(k).and_then(|c| c.cast::<IAudioSessionControl2>()) else { continue };
            if ctl.GetProcessId().ok() == Some(pid) {
                let active = ctl.GetState().map(|st| st == AudioSessionStateActive).unwrap_or(false);
                found = Some(found.unwrap_or(false) || active);
            }
        }
        if let Some(active) = found {
            let (id, name) = describe(&d);
            out.push((id, name, active));
        }
    }
    Ok(out)
}

/// Identifiant et nom d'un appareil.
unsafe fn describe(d: &windows::Win32::Media::Audio::IMMDevice) -> (String, String) {
    let id = d.GetId().map(|id| {
        let s = id.to_string().unwrap_or_default();
        CoTaskMemFree(Some(id.0 as _));
        s
    });
    let name = d.OpenPropertyStore(STGM_READ).and_then(|p| p.GetValue(&PKEY_Device_FriendlyName)).map(|v| v.to_string()).unwrap_or_default();
    (id.unwrap_or_default(), if name.is_empty() { "?".into() } else { name })
}

unsafe fn list(flow: windows::Win32::Media::Audio::EDataFlow) -> windows::core::Result<Vec<(String, String)>> {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let all = en.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
    let mut out = Vec::new();
    for i in 0..all.GetCount()? {
        let (id, name) = describe(&all.Item(i)?);
        if !id.is_empty() {
            out.push((id, name));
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
