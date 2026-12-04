//! Capture d'un écran entier, qui reste juste même avec un jeu en plein écran.
//!
//! Windows ne recompose pas l'écran quand une appli en plein écran affiche ses images directement
//! (« independent flip », jeux OpenGL, anciens moteurs) : une capture classique renvoie alors la
//! dernière image composée, c'est-à-dire l'écran au moment où on est arrivé dans le jeu.
//!
//! Pour une appli en plein écran, on pose donc devant elle, le temps de la capture, une fenêtre
//! invisible qui oblige Windows à recomposer l'écran (comme un Alt+Tab), puis on capture avec
//! Windows.Graphics.Capture en écartant la première image. En secours : la duplication du bureau
//! (DXGI), puis la capture de xcap. Tout échec passe au suivant, jamais de panique.
use crate::common::log;
use image::RgbaImage;
use std::time::{Duration, Instant};
use windows::{
    core::{factory, w, Interface},
    Graphics::{
        Capture::{Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
    },
    Win32::{
        Foundation::{COLORREF, E_FAIL, HINSTANCE, HMODULE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN},
            Direct3D11::{
                D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Resource, ID3D11Texture2D,
                D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ,
                D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
            },
            Dxgi::{
                Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED, DXGI_SAMPLE_DESC},
                CreateDXGIFactory1, IDXGIAdapter, IDXGIAdapter1, IDXGIDevice, IDXGIFactory1, IDXGIOutput, IDXGIOutput1,
                IDXGIResource, DXGI_OUTDUPL_FRAME_INFO,
            },
            Gdi::{GetMonitorInfoW, GetStockObject, MonitorFromPoint, BLACK_BRUSH, HBRUSH, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST},
        },
        System::{
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
            WinRT::{
                Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
                Graphics::Capture::IGraphicsCaptureItemInterop,
            },
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClassNameW, GetForegroundWindow, GetWindowRect,
            PeekMessageW, RegisterClassW, SetLayeredWindowAttributes, SetWindowDisplayAffinity, SetWindowPos, ShowWindow,
            TranslateMessage, HWND_TOPMOST, LWA_ALPHA, MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_SHOWNOACTIVATE,
            WDA_EXCLUDEFROMCAPTURE, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
            WS_EX_TRANSPARENT, WS_POPUP,
        },
    },
};

type R<T> = windows::core::Result<T>;

/// Une image est « récente » si Windows l'a composée au plus 40 ms avant la demande de capture.
const FRESH: i64 = 40 * 10_000; // en unités de 100 ns
/// Si la première image est ancienne, on attend une image récente au plus ce temps-là.
const WAIT: Duration = Duration::from_millis(250);

/// Capture tout l'écran `m`. Même taille et même contenu que `m.capture_image()` de xcap, mais à jour
/// même au-dessus d'un jeu en plein écran.
pub fn monitor(m: &xcap::Monitor) -> Option<RgbaImage> {
    let (Ok(x), Ok(y), Ok(w), Ok(h)) = (m.x(), m.y(), m.width(), m.height()) else {
        return m.capture_image().ok();
    };
    let hmon = unsafe { MonitorFromPoint(POINT { x: x + w as i32 / 2, y: y + h as i32 / 2 }, MONITOR_DEFAULTTONEAREST) };
    match fresh_shot(hmon) {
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

/// Rectangle de l'écran `hmon` si la fenêtre au premier plan le couvre (presque) entièrement :
/// jeu ou vidéo en plein écran, y compris pendant son changement de mode juste après un Alt+Tab.
fn fullscreen_on(hmon: HMONITOR) -> Option<RECT> {
    unsafe {
        let fg = GetForegroundWindow();
        let mut r = RECT::default();
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if fg.is_invalid() || GetWindowRect(fg, &mut r).is_err() || !GetMonitorInfoW(hmon, &mut mi).as_bool() {
            return None;
        }
        // le bureau lui-même couvre aussi tout l'écran
        let mut cls = [0u16; 32];
        let n = GetClassNameW(fg, &mut cls).max(0) as usize;
        if matches!(String::from_utf16_lossy(&cls[..n]).as_str(), "Progman" | "WorkerW") {
            return None;
        }
        let m = mi.rcMonitor;
        let inter = |a0: i32, a1: i32, b0: i32, b1: i32| (a1.min(b1) - a0.max(b0)).max(0) as i64;
        let covered = inter(r.left, r.right, m.left, m.right) * inter(r.top, r.bottom, m.top, m.bottom);
        let area = (m.right - m.left) as i64 * (m.bottom - m.top) as i64;
        (area > 0 && covered * 10 >= area * 9).then_some(m)
    }
}

fn fresh_shot(hmon: HMONITOR) -> R<RgbaImage> {
    let start = now_ticks();
    // Une appli en plein écran peut s'afficher sans passer par la composition de Windows : toute
    // capture (Windows.Graphics.Capture comme duplication du bureau) lit alors une image figée, même
    // datée de l'instant présent. On pose donc devant elle, le temps de la capture, une fenêtre
    // invisible (exclue de la capture, sans focus, traversée par la souris) : Windows doit recomposer
    // l'écran, comme pendant un Alt+Tab, et le jeu repasse par lui. On attend quelques images du jeu.
    let full = fullscreen_on(hmon);
    let cover = full.and_then(Cover::show);
    if cover.is_some() {
        std::thread::sleep(Duration::from_millis(120));
    }
    let (dev, ctx) = device(None)?;
    let shot = wgc(&dev, &ctx, hmon, start, full.is_some());
    drop((dev, ctx));
    let out = match shot {
        Ok((img, _, frames, _)) => {
            if full.is_some() {
                log(&format!("capture: fullscreen app, composition {}, {frames} frame(s)", if cover.is_some() { "forced" } else { "NOT forced" }));
            }
            Ok(img)
        }
        // Windows.Graphics.Capture indisponible : duplication du bureau
        Err(e) => {
            log(&format!("capture: graphics capture failed ({e}), trying desktop duplication"));
            dda(hmon, start).map(|(img, _)| img)
        }
    };
    drop(cover);
    out
}

/// Fenêtre invisible posée devant une appli en plein écran pendant une capture (voir `fresh_shot`).
/// Elle vit dans son propre fil, avec sa boucle de messages ; la lâcher la ferme.
struct Cover {
    stop: std::sync::mpsc::Sender<()>,
    th: Option<std::thread::JoinHandle<()>>,
}

impl Cover {
    fn show(r: RECT) -> Option<Cover> {
        let (stop, rx) = std::sync::mpsc::channel::<()>();
        let (ready_tx, ready) = std::sync::mpsc::channel::<bool>();
        let th = std::thread::spawn(move || unsafe {
            extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
                unsafe { DefWindowProcW(h, m, w, l) }
            }
            let inst = GetModuleHandleW(None).map(|m| HINSTANCE(m.0)).unwrap_or_default();
            let class = w!("ShirokapCaptureCover");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: inst,
                lpszClassName: class,
                hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                ..Default::default()
            };
            RegisterClassW(&wc); // déjà enregistrée après la première fois : sans importance
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                class,
                w!(""),
                WS_POPUP,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                None,
                None,
                Some(inst),
                None,
            );
            let Ok(hwnd) = hwnd else {
                let _ = ready_tx.send(false);
                return;
            };
            // presque transparente (1/255) et, si Windows le permet, absente des captures
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 1, LWA_ALPHA);
            let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            let _ = ready_tx.send(true);
            let end = Instant::now() + Duration::from_secs(5); // filet de sécurité
            let mut msg = MSG::default();
            loop {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if rx.try_recv().is_ok() || Instant::now() >= end {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            let _ = DestroyWindow(hwnd);
        });
        match ready.recv_timeout(Duration::from_millis(500)) {
            Ok(true) => Some(Cover { stop, th: Some(th) }),
            _ => {
                let _ = stop.send(());
                None
            }
        }
    }
}

impl Drop for Cover {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(t) = self.th.take() {
            let _ = t.join();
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
fn wgc(dev: &ID3D11Device, ctx: &ID3D11DeviceContext, hmon: HMONITOR, start: i64, full: bool) -> R<(RgbaImage, i64, u32, i64)> {
    let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(hmon)? };
    let dxgi: IDXGIDevice = dev.cast()?;
    let rt: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? }.cast()?;
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&rt, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, item.Size()?)?;
    let session = pool.CreateCaptureSession(&item)?;
    // sans cadre jaune ni curseur, si Windows le permet
    let _ = session.SetIsBorderRequired(false);
    let _ = session.SetIsCursorCaptureEnabled(false);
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

/// Duplication du bureau (DXGI) : renvoie l'image et son âge (100 ns).
fn dda(hmon: HMONITOR, start: i64) -> R<(RgbaImage, i64)> {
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
    let (dev, ctx) = device(Some(&adapter.cast()?))?;
    let dup = unsafe { output.cast::<IDXGIOutput1>()?.DuplicateOutput(&dev)? };
    let t0 = Instant::now();
    loop {
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut res: Option<IDXGIResource> = None;
        unsafe { dup.AcquireNextFrame(100, &mut info, &mut res)? };
        // LastPresentTime à 0 : seulement le curseur a bougé, pas d'image ; on en attend une autre
        if info.LastPresentTime != 0 {
            let got = match &res {
                Some(r) => r.cast::<ID3D11Texture2D>().and_then(|tex| read(&dev, &ctx, &tex)),
                None => Err(E_FAIL.into()),
            };
            let _ = unsafe { dup.ReleaseFrame() };
            let age = (start - qpc_to_ticks(info.LastPresentTime)).max(0);
            return got.map(|img| (img, age));
        }
        let _ = unsafe { dup.ReleaseFrame() };
        if t0.elapsed() >= Duration::from_millis(300) {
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
