//! Le pointeur de la souris, dessiné sur les images qui ne l'ont pas : les GIF (GDI) et les captures faites
//! par duplication du bureau (Windows donne le pointeur à part).
use image::RgbaImage;
use windows_sys::Win32::{
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::{DrawIconEx, GetCursorInfo, GetIconInfo, CURSORINFO, CURSOR_SHOWING, DI_NORMAL, ICONINFO},
};

/// Le pointeur, s'il est visible (un jeu peut le cacher).
fn shown() -> Option<CURSORINFO> {
    let mut ci: CURSORINFO = unsafe { std::mem::zeroed() };
    ci.cbSize = size_of::<CURSORINFO>() as u32;
    (unsafe { GetCursorInfo(&mut ci) } != 0 && ci.flags & CURSOR_SHOWING != 0 && !ci.hCursor.is_null()).then_some(ci)
}

/// Dessine le pointeur dans `dc`, dont le coin haut gauche montre le point (`x`, `y`) du bureau.
///
/// # Safety
/// `dc` doit être un contexte de dessin valide.
pub unsafe fn draw(dc: HDC, x: i32, y: i32) {
    let Some(ci) = shown() else { return };
    unsafe {
        let mut ii: ICONINFO = std::mem::zeroed();
        if GetIconInfo(ci.hCursor, &mut ii) != 0 {
            let cx = ci.ptScreenPos.x - ii.xHotspot as i32 - x;
            let cy = ci.ptScreenPos.y - ii.yHotspot as i32 - y;
            DrawIconEx(dc, cx, cy, ci.hCursor, 0, 0, 0, std::ptr::null_mut(), DI_NORMAL);
            if !ii.hbmMask.is_null() {
                DeleteObject(ii.hbmMask);
            }
            if !ii.hbmColor.is_null() {
                DeleteObject(ii.hbmColor);
            }
        }
    }
}

/// Les pixels autour du point `p` de l'image (x0, y0, largeur, hauteur), sans en sortir.
fn around(p: (i32, i32), w: i32, h: i32) -> Option<(i32, i32, i32, i32)> {
    const REACH: i32 = 160; // assez pour un très grand pointeur
    let (x0, y0) = ((p.0 - REACH).clamp(0, w), (p.1 - REACH).clamp(0, h));
    let (bw, bh) = ((p.0 + REACH).clamp(0, w) - x0, (p.1 + REACH).clamp(0, h) - y0);
    (bw > 0 && bh > 0).then_some((x0, y0, bw, bh))
}

/// Dessine le pointeur sur `img`, l'image d'un écran dont le coin haut gauche est au point (`left`, `top`) du
/// bureau. Le moindre échec laisse l'image telle quelle.
pub fn draw_on(img: &mut RgbaImage, left: i32, top: i32) {
    let Some(ci) = shown() else { return };
    let (w, h) = (img.width() as i32, img.height() as i32);
    let Some((x0, y0, bw, bh)) = around((ci.ptScreenPos.x - left, ci.ptScreenPos.y - top), w, h) else { return };
    unsafe {
        let mem = CreateCompatibleDC(std::ptr::null_mut());
        if mem.is_null() {
            return;
        }
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = bw;
        bmi.bmiHeader.biHeight = -bh; // de haut en bas
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(mem, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if !dib.is_null() && !bits.is_null() {
            let old = SelectObject(mem, dib);
            {
                let px = std::slice::from_raw_parts_mut(bits as *mut u8, (bw * bh * 4) as usize);
                copy(img, px, (x0, y0, bw), true);
            }
            draw(mem, left + x0, top + y0);
            GdiFlush();
            let px = std::slice::from_raw_parts_mut(bits as *mut u8, (bw * bh * 4) as usize);
            copy(img, px, (x0, y0, bw), false);
            SelectObject(mem, old);
        }
        if !dib.is_null() {
            DeleteObject(dib);
        }
        DeleteDC(mem);
    }
}

/// Copie un morceau de l'image (RGBA) vers les pixels de Windows (BGRA), ou l'inverse. `x0`, `y0`, `bw` : son
/// coin et sa largeur ; sa hauteur vient de la taille de `px`.
fn copy(img: &mut RgbaImage, px: &mut [u8], (x0, y0, bw): (i32, i32, i32), out: bool) {
    let row = img.width() as usize * 4;
    let (x, len) = (x0 as usize * 4, bw as usize * 4);
    for (line, p) in img.chunks_exact_mut(row).skip(y0 as usize).zip(px.chunks_exact_mut(len)) {
        for (a, b) in line[x..x + len].chunks_exact_mut(4).zip(p.chunks_exact_mut(4)) {
            if out {
                b.copy_from_slice(&[a[2], a[1], a[0], 0]);
            } else {
                a.copy_from_slice(&[b[2], b[1], b[0], 255]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_inside_the_picture() {
        assert_eq!(around((500, 400), 1920, 1080), Some((340, 240, 320, 320)));
        assert_eq!(around((5, 1079), 1920, 1080), Some((0, 919, 165, 161)));
        assert_eq!(around((-500, 400), 1920, 1080), None); // sur un autre écran
        assert_eq!(around((2500, 400), 1920, 1080), None);
    }

    #[test]
    fn only_the_piece_changes() {
        let before = RgbaImage::from_fn(50, 40, |x, y| image::Rgba([x as u8, y as u8, 7, 255]));
        let mut img = before.clone();
        let mut px = vec![0u8; 10 * 8 * 4];
        copy(&mut img, &mut px, (30, 20, 10), true);
        assert_eq!(px[..4], [7, 20, 30, 0]); // BGRA
        copy(&mut img, &mut px, (30, 20, 10), false);
        assert_eq!(img, before); // aller-retour exact
        px[4..8].copy_from_slice(&[1, 2, 3, 0]);
        copy(&mut img, &mut px, (30, 20, 10), false);
        let n = img.pixels().zip(before.pixels()).filter(|(a, b)| a != b).count();
        assert_eq!((n, img.get_pixel(31, 20).0), (1, [3, 2, 1, 255]));
    }
}
