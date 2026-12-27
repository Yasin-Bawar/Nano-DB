//! Shelf labels with a QR code, for printing.
//!
//! **Nothing is stored.** The code is derived from the part's number every time
//! it is asked for, so there is no saved image to go stale when a part is
//! renumbered, nothing to synchronize, and no way for the label on the shelf to
//! disagree with the catalog.
//!
//! The QR carries the part number (`sku`) and nothing else — not a URL, not
//! JSON. `parts.lookup` already matches a part number, an internal code or any
//! barcode, so the same scan works at the counter, on the receiving bench and
//! in the count sheet, and a scanner that reads it as plain keyboard input
//! lands the right text in the search box.
//!
//! The SVG is rendered here rather than in the browser so a label prints with
//! no network and no script in the print view.

use nano_shared::Permission;
use qrcode::render::svg;
use qrcode::{EcLevel, QrCode};
use rusqlite::Connection;
use serde_json::{json, Value};

use super::p;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::session::Ctx;

/// How many labels one print run may hold. A sheet of 24 is the usual stock, so
/// this is several sheets and still a response of sensible size.
const MAX_LABELS: usize = 200;

/// One QR code as an SVG fragment.
///
/// `EcLevel::M` recovers about 15% of a damaged code. A label on a parts bin
/// gets oil and dust on it, and the alternative — `L` — buys a slightly smaller
/// code in exchange for failing to scan when it is dirty, which is exactly when
/// it is needed.
fn qr_svg(text: &str, size: u32) -> ApiResult<String> {
    let code = QrCode::with_error_correction_level(text.as_bytes(), EcLevel::M)
        .map_err(|e| ApiError::new("INTERNAL", format!("ساخت QR ناموفق بود: {e}")))?;
    let out = code
        .render::<svg::Color>()
        .min_dimensions(size, size)
        .max_dimensions(size, size)
        .quiet_zone(true)
        .dark_color(svg::Color("#000000"))
        .light_color(svg::Color("#ffffff"))
        .build();
    // The renderer prefixes an XML declaration, which is a parse error inside
    // an HTML document. The label is inlined into the print view, so it has to
    // start at the `<svg>` element.
    Ok(match out.find("<svg") {
        Some(i) => out[i..].to_string(),
        None => out,
    })
}

#[derive(serde::Deserialize, Default)]
struct Args {
    /// One part, or many for a sheet. Both are accepted because printing a
    /// single label after adding a part and printing a sheet after a delivery
    /// are both normal.
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    ids: Vec<String>,
    /// Side of the code in pixels. The print stylesheet sizes the label; this
    /// only decides how fine the rendered squares are.
    #[serde(default)]
    size: Option<u32>,
}

/// Labels for one or more parts: everything printed on the sticker, plus the
/// code itself.
pub fn labels(conn: &Connection, ctx: &Ctx, params: Value) -> ApiResult<Value> {
    ctx.require(Permission::PartsView)?;
    let a: Args = p(params)?;
    let mut ids: Vec<String> = a.ids;
    if let Some(id) = a.id.filter(|s| !s.is_empty()) {
        ids.insert(0, id);
    }
    ids.retain(|s| !s.trim().is_empty());
    ids.dedup();
    if ids.is_empty() {
        return Err(ApiError::validation("ids", "قطعه‌ای برای چاپ انتخاب نشده است"));
    }
    if ids.len() > MAX_LABELS {
        return Err(ApiError::business(format!("حد اکثر {MAX_LABELS} لیبل در یک چاپ")));
    }
    let size = a.size.unwrap_or(160).clamp(60, 600);

    let mut out = Vec::with_capacity(ids.len());
    for id in &ids {
        let part = db::get_row(conn, "parts", id)?
            .filter(|r| r["deleted"] != json!(true))
            .ok_or_else(|| ApiError::not_found("قطعه پیدا نشد"))?;
        // What the scan should produce. The part number first because it is
        // what a supplier's invoice and the shop both call the part; the
        // internal code is the fallback for a row that somehow has no number.
        let payload = part["sku"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| part["code"].as_str().map(str::trim).filter(|s| !s.is_empty()))
            .ok_or_else(|| ApiError::business("این قطعه نه نمبر دارد و نه کد؛ لیبل ساخته نمی‌شود"))?
            .to_string();
        out.push(json!({
            "id": part["id"],
            "code": part["code"],
            "sku": part["sku"],
            "name_fa": part["name_fa"],
            "name_en": part["name_en"],
            "unit": part["unit"],
            "barcode": part["barcode"],
            "sale_price": part["sale_price"],
            "wholesale_price": part["wholesale_price"],
            "storage_location": part["storage_location"],
            "qr_text": payload,
            "qr_svg": qr_svg(&payload, size)?,
        }));
    }
    Ok(json!({ "rows": out, "size": size }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The label is inlined into an HTML print view, so the fragment must begin
    /// at `<svg>`: an XML declaration in the middle of a document is a parse
    /// error, and the code would not appear at all.
    #[test]
    fn renders_a_scannable_svg_fragment() {
        let svg = qr_svg("BRK-1234", 160).unwrap();
        assert!(svg.starts_with("<svg"), "{svg:.60}");
        assert!(!svg.contains("<?xml"), "the XML declaration must be stripped");
        assert!(svg.contains("</svg>"));
        // The renderer draws the dark modules as a path or rects; either way an
        // empty code would have none of them.
        assert!(svg.contains("#000000"), "the code has no dark modules");
    }

    /// A longer part number must still fit: the version grows with the data,
    /// and a failure here would mean a label that cannot be printed at all.
    #[test]
    fn handles_a_long_part_number() {
        let text = "SUPPLIER-PART-NUMBER-WITH-A-VERY-LONG-TAIL-0001234567890";
        assert!(qr_svg(text, 200).is_ok());
    }
}
