//! Capture d'un écran entier, qui reste juste même avec un jeu en plein écran.
//!
//! Windows ne recompose pas l'écran quand une appli en plein écran affiche ses images directement
//! (« independent flip », jeux OpenGL, anciens moteurs) : une capture classique renvoie alors la
//! dernière image composée, c'est-à-dire l'écran au moment où on est arrivé dans le jeu.
//!
//! On utilise donc nous-mêmes Windows.Graphics.Capture (la même API que xcap) en vérifiant l'heure
//! de chaque image : si la première est ancienne, on attend une image récente (la capture force
//! Windows à recomposer). S'il n'en vient pas, on essaie la duplication du bureau (DXGI), puis, en
//! dernier recours, la capture de xcap. Tout échec renvoie `None` ou passe au suivant, jamais de panique.
use crate::common::log;
use image::RgbaImage;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::{
    core::{factory, Interface},
    Graphics::{
        Capture::{Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
    },
    Win32::{
        Foundation::{E_FAIL, HMODULE, POINT, RECT},
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN},
            Direct3D11::{
                D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Resource, ID3D11Texture2D,
                D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ,
                D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
            },
            Dxgi::{
                Common::{DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED, DXGI_SAMPLE_DESC},
                CreateDXGIFactory1, IDXGIAdapter, IDXGIAdapter1, IDXGIDevice, IDXGIFactory1, IDXGIOutput, IDXGIOutput1, IDXGIOutput6,
                IDXGIResource, DXGI_OUTDUPL_FRAME_INFO,
            },
            Gdi::{GetMonitorInfoW, MonitorFromPoint, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST},
        },
        System::{
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
            WinRT::{
                Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
                Graphics::Capture::IGraphicsCaptureItemInterop,
            },
        },
        UI::WindowsAndMessaging::{GetClassNameW, GetCursorInfo, GetForegroundWindow, GetWindowRect, CURSORINFO, CURSOR_SHOWING},
    },
};

type R<T> = windows::core::Result<T>;

/// Une image est « récente » si Windows l'a composée au plus 40 ms avant la demande de capture.
const FRESH: i64 = 40 * 10_000; // en unités de 100 ns
/// Si la première image est ancienne, on attend une image récente au plus ce temps-là.
const WAIT: Duration = Duration::from_millis(250);

/// Capture tout l'écran `m`. Même taille et même contenu que `m.capture_image()` de xcap, mais à jour
/// même au-dessus d'un jeu en plein écran. `cursor` : avec le pointeur de la souris.
pub fn monitor(m: &xcap::Monitor, cursor: bool) -> Option<RgbaImage> {
    let (Ok(x), Ok(y), Ok(w), Ok(h)) = (m.x(), m.y(), m.width(), m.height()) else {
        return m.capture_image().ok();
    };
    let hmon = unsafe { MonitorFromPoint(POINT { x: x + w as i32 / 2, y: y + h as i32 / 2 }, MONITOR_DEFAULTTONEAREST) };
    match fresh_shot(hmon, cursor) {
        Ok(img) => Some(img),
        Err(e) => {
            log(&format!("capture: falling back to the basic capture ({e})"));
            m.capture_image().ok()
        }
    }
}

/// Heure actuelle, dans l'échelle des images de Windows.Graphics.Capture (100 ns, compteur de performance).
fn now_ticks() -> i64 {
    let (mut c, mut f) = (0i64, 0i64);
    unsafe {
        let _ = QueryPerformanceCounter(&mut c);
        let _ = QueryPerformanceFrequency(&mut f);
    }
    if f <= 0 {
        return 0;
    }
    (c as i128 * 10_000_000 / f as i128) as i64
}

/// La fenêtre au premier plan couvre-t-elle tout l'écran `hmon` (jeu ou vidéo en plein écran) ?
fn fullscreen_on(hmon: HMONITOR) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        let mut r = RECT::default();
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if fg.is_invalid() || GetWindowRect(fg, &mut r).is_err() || !GetMonitorInfoW(hmon, &mut mi).as_bool() {
            return false;
        }
        // le bureau lui-même couvre aussi tout l'écran
        let mut cls = [0u16; 32];
        let n = GetClassNameW(fg, &mut cls).max(0) as usize;
        if matches!(String::from_utf16_lossy(&cls[..n]).as_str(), "Progman" | "WorkerW") {
            return false;
        }
        let m = mi.rcMonitor;
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

/// Le pointeur de la souris, s'il est visible : sa position dans l'image de l'écran `hmon`.
fn pointer_on(hmon: HMONITOR) -> Option<(i32, i32)> {
    let mut ci = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        GetCursorInfo(&mut ci).ok()?;
        if ci.flags != CURSOR_SHOWING || !GetMonitorInfoW(hmon, &mut mi).as_bool() {
            return None;
        }
    }
    Some((ci.ptScreenPos.x - mi.rcMonitor.left, ci.ptScreenPos.y - mi.rcMonitor.top))
}

/// Dessine le pointeur sur l'image de l'écran `hmon` (la duplication du bureau ne le donne pas).
fn draw_pointer(img: &mut RgbaImage, hmon: HMONITOR) {
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if unsafe { GetMonitorInfoW(hmon, &mut mi) }.as_bool() {
        crate::pointer::draw_on(img, mi.rcMonitor.left, mi.rcMonitor.top);
    }
}

/// Les deux images montrent-elles le même écran, à part ce qui touche au pointeur placé en `p` ?
fn same_but_pointer(a: &RgbaImage, b: &RgbaImage, p: (i32, i32)) -> bool {
    const REACH: i32 = 128; // taille d'un grand pointeur, en pixels
    let w = a.width().max(1) as usize;
    a.dimensions() == b.dimensions()
        && a.as_raw().chunks_exact(4).zip(b.as_raw().chunks_exact(4)).enumerate().all(|(i, (c, d))| {
            c[..3] == d[..3] || (((i % w) as i32 - p.0).abs() <= REACH && ((i / w) as i32 - p.1).abs() <= REACH)
        })
}

fn fresh_shot(hmon: HMONITOR, cursor: bool) -> R<RgbaImage> {
    let start = now_ticks();
    let full = fullscreen_on(hmon);
    // appli en plein écran qui bouge (un jeu) : la duplication du bureau d'abord. Elle donne en un instant une
    // image affichée après la demande, alors que l'autre méthode peut attendre pour rien, et cache la souris
    // du joueur pendant ce temps. Au moindre doute (rien de nouveau, HDR, refus), on fait comme d'habitude.
    if full {
        if let Ok((mut img, _)) = dda(hmon, start, true) {
            log("capture: fullscreen app, fresh image from desktop duplication");
            if cursor {
                draw_pointer(&mut img, hmon);
            }
            return Ok(img);
        }
    }
    let (dev, ctx) = device(None)?;
    let (img, age, frames, first) = wgc(&dev, &ctx, hmon, start, full, cursor)?;
    // une première image ancienne trahit aussi une appli qui court-circuite la composition, même si
    // on ne l'a pas reconnue comme plein écran (juste après un Alt+Tab, pendant un changement de mode…)
    let suspect = full || first > FRESH;
    // en plein écran, une seule image reçue ne prouve rien (elle peut être resservie) : on vérifie
    if age <= FRESH && (!full || frames >= 2) {
        if suspect {
            log(&format!(
                "capture: {} fresh image after {frames} frame(s) ({} ms old, first one {} ms old)",
                if full { "fullscreen app," } else { "outdated first image," },
                age / 10_000,
                first / 10_000
            ));
        }
        return Ok(img);
    }
    // pas d'image récente : on essaie la duplication du bureau
    drop((dev, ctx));
    let pointer = if cursor { pointer_on(hmon) } else { None };
    match dda(hmon, start, false) {
        // rien ne bougeait à l'écran : la première image était la bonne, et elle seule montre la souris
        Ok((dimg, _)) if pointer.is_some_and(|p| same_but_pointer(&img, &dimg, p)) => {
            log(&format!("capture: still screen (fullscreen: {full}), graphics capture confirmed by desktop duplication"));
            Ok(img)
        }
        Ok((mut dimg, dage)) if dimg.dimensions() == img.dimensions() => {
            log(&format!(
                "capture: no fresh image (fullscreen: {full}), graphics capture {} ms old after {frames} frame(s), using desktop duplication ({} ms old)",
                age / 10_000,
                dage / 10_000
            ));
            if cursor {
                draw_pointer(&mut dimg, hmon);
            }
            Ok(dimg)
        }
        Ok(_) => {
            log("capture: desktop duplication size differs, keeping graphics capture image");
            Ok(img)
        }
        Err(e) => {
            log(&format!(
                "capture: no fresh image (fullscreen: {full}), graphics capture {} ms old after {frames} frame(s), desktop duplication failed ({e}): the image may be outdated",
                age / 10_000
            ));
            Ok(img)
        }
    }
}

/// Appareil Direct3D 11, sur la carte graphique `adapter` (ou celle par défaut).
fn device(adapter: Option<&IDXGIAdapter>) -> R<(ID3D11Device, ID3D11DeviceContext)> {
    let (mut dev, mut ctx) = (None, None);
    let driver = if adapter.is_some() { D3D_DRIVER_TYPE_UNKNOWN } else { D3D_DRIVER_TYPE_HARDWARE };
    unsafe {
        D3D11CreateDevice(
            adapter,
            driver,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut dev),
            None,
            Some(&mut ctx),
        )?;
    }
    match (dev, ctx) {
        (Some(d), Some(c)) => Ok((d, c)),
        _ => Err(E_FAIL.into()),
    }
}

/// Windows.Graphics.Capture : renvoie l'image, son âge (100 ns), le nombre d'images reçues et l'âge de la première.
/// Avec `full` (appli en plein écran au premier plan), la première image est toujours écartée : Windows
/// peut la resservir telle qu'au moment où on est arrivé dans l'appli, même avec une heure récente.
fn wgc(dev: &ID3D11Device, ctx: &ID3D11DeviceContext, hmon: HMONITOR, start: i64, full: bool, cursor: bool) -> R<(RgbaImage, i64, u32, i64)> {
    let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(hmon)? };
    let dxgi: IDXGIDevice = dev.cast()?;
    let rt: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? }.cast()?;
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&rt, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, item.Size()?)?;
    let session = pool.CreateCaptureSession(&item)?;
    // sans cadre jaune, et le pointeur seulement s'il est demandé, si Windows le permet
    let _ = session.SetIsBorderRequired(false);
    let _ = session.SetIsCursorCaptureEnabled(cursor);
    session.StartCapture()?;

    let t0 = Instant::now();
    let mut best: Option<(Direct3D11CaptureFrame, i64)> = None;
    let mut frames = 0u32;
    let mut first = 0i64;
    loop {
        // on garde la plus récente des images arrivées
        while let Ok(f) = pool.TryGetNextFrame() {
            frames += 1;
            let t = f.SystemRelativeTime().map(|d| d.Duration).unwrap_or(0);
            if frames == 1 {
                first = (start - t).max(0);
            }
            if let Some((old, _)) = best.replace((f, t)) {
                let _ = old.Close();
            }
        }
        let waited = t0.elapsed();
        match &best {
            Some((_, t)) if start - t <= FRESH && (!full || frames >= 2) => break,
            Some(_) if waited >= WAIT => break,
            None if waited >= Duration::from_secs(2) => break,
            _ => std::thread::sleep(Duration::from_millis(2)),
        }
    }
    let result = match &best {
        Some((f, t)) => {
            let tex: ID3D11Texture2D = unsafe { f.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()? };
            read(dev, ctx, &tex).map(|img| (img, (start - t).max(0), frames, first))
        }
        None => Err(E_FAIL.into()),
    };
    if let Some((f, _)) = best {
        let _ = f.Close();
    }
    let _ = session.Close();
    let _ = pool.Close();
    result
}

/// Y a-t-il une carte graphique NVIDIA dans ce PC ?
pub fn has_nvidia() -> bool {
    let Ok(fac) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else { return false };
    (0..).map_while(|i| unsafe { fac.EnumAdapters1(i) }.ok()).any(|a| unsafe { a.GetDesc() }.is_ok_and(|d| d.VendorId == 0x10DE))
}

/// Duplication du bureau (DXGI) : renvoie l'image et son âge (100 ns). `quick` : seulement si l'écran bouge ;
/// la première image, qui peut être une ancienne resservie, est écartée, et on n'attend pas plus de 0,1 s.
fn dda(hmon: HMONITOR, start: i64, quick: bool) -> R<(RgbaImage, i64)> {
    // Windows n'accepte qu'une duplication à la fois par programme : des captures en rafale passent chacune à leur tour
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let fac: IDXGIFactory1 = unsafe { CreateDXGIFactory1()? };
    let mut found: Option<(IDXGIAdapter1, IDXGIOutput)> = None;
    'search: for i in 0.. {
        let Ok(a) = (unsafe { fac.EnumAdapters1(i) }) else { break };
        for j in 0.. {
            let Ok(o) = (unsafe { a.EnumOutputs(j) }) else { break };
            if unsafe { o.GetDesc() }.map(|d| d.Monitor == hmon).unwrap_or(false) {
                found = Some((a, o));
                break 'search;
            }
        }
    }
    let (adapter, output) = found.ok_or(windows::core::Error::from(E_FAIL))?;
    // écran tourné : l'image dupliquée n'est pas redressée, on laisse tomber
    let rot = unsafe { output.GetDesc()? }.Rotation;
    if rot != DXGI_MODE_ROTATION_IDENTITY && rot != DXGI_MODE_ROTATION_UNSPECIFIED {
        return Err(E_FAIL.into());
    }
    // écran HDR : les couleurs peuvent différer d'une méthode à l'autre, on garde celle d'avant
    if quick && unsafe { output.cast::<IDXGIOutput6>()?.GetDesc1()? }.ColorSpace != DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709 {
        return Err(E_FAIL.into());
    }
    let (dev, ctx) = device(Some(&adapter.cast()?))?;
    let dup = unsafe { output.cast::<IDXGIOutput1>()?.DuplicateOutput(&dev)? };
    let t0 = Instant::now();
    let (wait, total) = if quick { (60, 100) } else { (100, 300) };
    let mut seen = 0u32;
    loop {
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut res: Option<IDXGIResource> = None;
        unsafe { dup.AcquireNextFrame(wait, &mut info, &mut res)? };
        // LastPresentTime à 0 : seulement le curseur a bougé, pas d'image ; on en attend une autre
        if info.LastPresentTime != 0 {
            seen += 1;
        }
        let shown_at = qpc_to_ticks(info.LastPresentTime);
        if info.LastPresentTime != 0 && (!quick || (seen >= 2 && shown_at >= start)) {
            let got = match &res {
                Some(r) => r.cast::<ID3D11Texture2D>().and_then(|tex| read(&dev, &ctx, &tex)),
                None => Err(E_FAIL.into()),
            };
            let _ = unsafe { dup.ReleaseFrame() };
            let age = (start - shown_at).max(0);
            return got.map(|img| (img, age));
        }
        let _ = unsafe { dup.ReleaseFrame() };
        if t0.elapsed() >= Duration::from_millis(total) {
            return Err(E_FAIL.into());
        }
    }
}

fn qpc_to_ticks(c: i64) -> i64 {
    let mut f = 0i64;
    unsafe {
        let _ = QueryPerformanceFrequency(&mut f);
    }
    if f <= 0 {
        return 0;
    }
    (c as i128 * 10_000_000 / f as i128) as i64
}

/// Copie une texture BGRA de la carte graphique dans une image RGBA (opaque).
fn read(dev: &ID3D11Device, ctx: &ID3D11DeviceContext, tex: &ID3D11Texture2D) -> R<RgbaImage> {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe { tex.GetDesc(&mut desc) };
    if desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM || desc.Width == 0 || desc.Height == 0 {
        return Err(E_FAIL.into());
    }
    let mut sd = desc;
    sd.MipLevels = 1;
    sd.ArraySize = 1;
    sd.SampleDesc = DXGI_SAMPLE_DESC { Count: 1, Quality: 0 };
    sd.BindFlags = 0;
    sd.MiscFlags = 0;
    sd.Usage = D3D11_USAGE_STAGING;
    sd.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
    let mut staging = None;
    unsafe { dev.CreateTexture2D(&sd, None, Some(&mut staging))? };
    let staging: ID3D11Resource = staging.ok_or(windows::core::Error::from(E_FAIL))?.cast()?;
    let src: ID3D11Resource = tex.cast()?;
    unsafe { ctx.CopyResource(Some(&staging), Some(&src)) };
    let mut m = D3D11_MAPPED_SUBRESOURCE::default();
    unsafe { ctx.Map(Some(&staging), 0, D3D11_MAP_READ, 0, Some(&mut m))? };
    let (w, h) = (desc.Width as usize, desc.Height as usize);
    let pitch = m.RowPitch as usize;
    let mut out = vec![0u8; w * h * 4];
    if !m.pData.is_null() && pitch >= w * 4 {
        let base = m.pData as *const u8;
        for y in 0..h {
            let row = unsafe { std::slice::from_raw_parts(base.add(y * pitch), w * 4) };
            for (d, s) in out[y * w * 4..(y + 1) * w * 4].chunks_exact_mut(4).zip(row.chunks_exact(4)) {
                d.copy_from_slice(&[s[2], s[1], s[0], 255]);
            }
        }
    }
    unsafe { ctx.Unmap(Some(&staging), 0) };
    RgbaImage::from_raw(w as u32, h as u32, out).ok_or(windows::core::Error::from(E_FAIL))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn still_screen_keeps_the_pointer() {
        let screen = RgbaImage::from_fn(640, 480, |x, y| image::Rgba([x as u8, y as u8, 90, 255]));
        let paint = |x0: u32, y0: u32| {
            let mut m = screen.clone();
            (0..32).for_each(|d| m.put_pixel(x0 + d, y0 + d, image::Rgba([255, 255, 255, 255])));
            m
        };
        assert!(same_but_pointer(&screen, &screen, (300, 200))); // pointeur sur un autre écran
        assert!(same_but_pointer(&paint(300, 200), &screen, (300, 200)));
        assert!(!same_but_pointer(&paint(300, 200), &screen, (20, 20))); // autre chose a changé
        assert!(!same_but_pointer(&paint(0, 0), &paint(600, 440), (0, 0)));
        assert!(!same_but_pointer(&screen, &RgbaImage::new(640, 479), (0, 0)));
    }
}
