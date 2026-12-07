//! Reconnaissance de texte (OCR) d'une image, avec le moteur intégré à Windows 10/11
//! (Windows.Media.Ocr) : hors ligne, rien n'est envoyé sur Internet, aucune dépendance en plus.
//! Il lit les langues de reconnaissance installées dans Windows (en général celles du système).
use image::RgbaImage;
use windows::{
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
};

/// Pourquoi la lecture n'a rien donné.
pub enum OcrError {
    /// Aucune langue de reconnaissance de texte n'est installée dans Windows.
    NoLanguage,
    /// Autre échec (message pour le journal).
    Failed(String),
}

/// Lit le texte de l'image : une ligne de texte par ligne reconnue (vide si l'image n'en contient pas).
pub fn read_text(img: &RgbaImage) -> Result<String, OcrError> {
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| OcrError::NoLanguage)?;
    let fail = |e: windows::core::Error| OcrError::Failed(e.to_string());

    // le moteur lit mieux un petit texte agrandi ; il refuse les images plus grandes que sa limite
    let max = OcrEngine::MaxImageDimension().unwrap_or(4096).max(1);
    let (w, h) = img.dimensions();
    let mut k = if w.max(h) < 1000 { 2.0 } else { 1.0 };
    let longest = w.max(h) as f32 * k;
    if longest > max as f32 {
        k *= max as f32 / longest;
    }
    let scaled;
    let src = if (k - 1.0f32).abs() > 0.01 {
        let nw = ((w as f32 * k).round() as u32).clamp(1, max);
        let nh = ((h as f32 * k).round() as u32).clamp(1, max);
        scaled = image::imageops::resize(img, nw, nh, image::imageops::FilterType::CatmullRom);
        &scaled
    } else {
        img
    };

    // RGBA -> BGRA, le format attendu par le moteur
    let mut bgra = src.as_raw().clone();
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    let writer = DataWriter::new().map_err(fail)?;
    writer.WriteBytes(&bgra).map_err(fail)?;
    let buffer = writer.DetachBuffer().map_err(fail)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, src.width() as i32, src.height() as i32).map_err(fail)?;

    let result = engine.RecognizeAsync(&bitmap).map_err(fail)?.join().map_err(fail)?;
    let lines = result.Lines().map_err(fail)?;
    let mut out: Vec<String> = Vec::new();
    for i in 0..lines.Size().map_err(fail)? {
        let t = lines.GetAt(i).and_then(|l| l.Text()).map_err(fail)?.to_string();
        if !t.trim().is_empty() {
            out.push(t);
        }
    }
    Ok(out.join("\r\n"))
}
