// The sheet of small pieces (cards, tags, invitations): the customer's one-page PDF placed as many
// times as fits on an A4, with crop marks, to be sent to the customer as the proof and, once the
// order is approved, printed as many times as the quote says (orders.rs: `Sheet`, mod.rs).
//
// Pure Rust (lopdf): the page becomes a Form XObject drawn once per piece, clipped to the piece's
// own size, so a file with bleed is cut to size and one without is placed as it is. The count per
// sheet is the one the quote already charged (orders::per_sheet on an A4 with no spacing).

use std::path::Path;

use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Dictionary, Document, Object, Stream};

/// Points in a millimetre.
const MM: f64 = 72.0 / 25.4;
/// The sheet: A4, in millimetres.
const SHEET: (f64, f64) = (210.0, 297.0);
/// A customer's PDF is read up to this much once decompressed (untrusted input).
const MAX_CONTENT: usize = 32 * 1024 * 1024;
/// A printer cannot print to the border: less space than this at the edge is a tight sheet.
const PRINTER_MM: f64 = 4.0;
/// The file's page may be this much smaller than the piece (rounding in the size the customer said).
const SMALLER_MM: f64 = 2.0;

/// How the pieces sit on one sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub cols: u32,
    pub rows: u32,
    /// The piece is turned a quarter to fit more.
    pub rotated: bool,
    /// The piece as placed (width, height), mm.
    pub cell: (f64, f64),
    /// Space between one piece and the next, horizontally and vertically, mm (0: side by side, cut
    /// with the guillotine along the shared edges).
    pub gap: (f64, f64),
    /// Space between the pieces and the border of the sheet, mm.
    pub border: (f64, f64),
}

impl Layout {
    pub fn per_sheet(&self) -> u32 {
        self.cols * self.rows
    }

    /// Almost no border: the printer may cut the edge, so the owner looks first.
    pub fn tight(&self) -> bool {
        self.border.0 < PRINTER_MM || self.border.1 < PRINTER_MM
    }

    /// Where the piece of column `c` and row `r` starts (mm, from the sheet's bottom left).
    fn origin(&self, c: u32, r: u32) -> (f64, f64) {
        (self.border.0 + f64::from(c) * (self.cell.0 + self.gap.0), self.border.1 + f64::from(r) * (self.cell.1 + self.gap.1))
    }
}

/// The best way to place a piece of this size (width, height, mm) on an A4, either way round; None
/// when it does not fit. The same count the quote charges (orders::per_sheet): spaced out, with a
/// crop mark at each corner, when there is room for that; side by side when there is not.
pub fn layout(piece: (f64, f64)) -> Option<Layout> {
    let count = |w: f64, h: f64| -> (u32, u32) { ((SHEET.0 / w).floor() as u32, (SHEET.1 / h).floor() as u32) };
    let (a, b) = (count(piece.0, piece.1), count(piece.1, piece.0));
    let rotated = a.0 * a.1 < b.0 * b.1;
    let ((cols, rows), cell) = if rotated { (b, (piece.1, piece.0)) } else { (a, piece) };
    if cols == 0 || rows == 0 {
        return None;
    }
    let spaced = ((SHEET.0 - f64::from(cols) * cell.0) / f64::from(cols + 1), (SHEET.1 - f64::from(rows) * cell.1) / f64::from(rows + 1));
    if spaced.0 >= PRINTER_MM && spaced.1 >= PRINTER_MM {
        return Some(Layout { cols, rows, rotated, cell, gap: spaced, border: spaced });
    }
    let border = ((SHEET.0 - f64::from(cols) * cell.0) / 2.0, (SHEET.1 - f64::from(rows) * cell.1) / 2.0);
    Some(Layout { cols, rows, rotated, cell, gap: (0.0, 0.0), border })
}

/// What was built.
#[derive(Clone, Debug, PartialEq)]
pub struct Built {
    pub layout: Layout,
}

fn number(doc: &Document, object: &Object) -> Option<f64> {
    match object {
        Object::Integer(i) => Some(*i as f64),
        Object::Real(r) => Some(f64::from(*r)),
        Object::Reference(id) => doc.get_object(*id).ok().and_then(|o| number(doc, o)),
        _ => None,
    }
}

/// An attribute of a page, or of the page tree above it (Resources, MediaBox and Rotate are inherited).
fn inherited(doc: &Document, page: lopdf::ObjectId, key: &[u8]) -> Option<Object> {
    let mut id = page;
    for _ in 0..16 {
        let dict = doc.get_dictionary(id).ok()?;
        if let Ok(value) = dict.get(key) {
            return Some(value.clone());
        }
        id = dict.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

fn media_box(doc: &Document, page: lopdf::ObjectId) -> Option<[f64; 4]> {
    let boxed = inherited(doc, page, b"MediaBox")?;
    let Object::Array(items) = (match boxed {
        Object::Reference(id) => doc.get_object(id).ok()?.clone(),
        other => other,
    }) else {
        return None;
    };
    let values: Vec<f64> = items.iter().filter_map(|o| number(doc, o)).collect();
    let [x0, y0, x1, y1] = values.get(..4)?.try_into().ok()?;
    let (x0, x1) = (x0.min(x1), x0.max(x1));
    let (y0, y1) = (y0.min(y1), y0.max(y1));
    (x1 - x0 > 1.0 && y1 - y0 > 1.0).then_some([x0, y0, x1, y1])
}

fn real(v: f64) -> Object {
    Object::Real(v as f32)
}

fn op(name: &str, operands: Vec<f64>) -> Operation {
    Operation::new(name, operands.into_iter().map(real).collect())
}

/// The sheet: `source` (one page) placed on an A4 as many times as the piece fits, saved to `out`.
/// `piece` is the finished size the customer asked for (width, height, mm), in any order.
pub fn build(source: &Path, out: &Path, piece: (f64, f64)) -> Result<Built, String> {
    let wrong = |e: lopdf::Error| e.to_string();
    let mut doc = Document::load(source).map_err(wrong)?;
    let pages = doc.get_pages();
    if pages.len() != 1 {
        return Err("o arquivo não tem uma página só".into());
    }
    let page = *pages.values().next().ok_or("o arquivo não tem página")?;
    if let Some(rotate) = inherited(&doc, page, b"Rotate").and_then(|o| number(&doc, &o)) {
        if (rotate as i64).rem_euclid(360) != 0 {
            return Err("a página está girada".into());
        }
    }
    let media = media_box(&doc, page).ok_or("o arquivo não diz o tamanho da página")?;
    let (page_w, page_h) = ((media[2] - media[0]) / MM, (media[3] - media[1]) / MM);
    // The piece is held like the page: a landscape file makes a landscape piece.
    let piece = if (page_w >= page_h) == (piece.0 >= piece.1) { piece } else { (piece.1, piece.0) };
    if page_w < piece.0 - SMALLER_MM || page_h < piece.1 - SMALLER_MM {
        return Err("a página do arquivo é menor que a peça".into());
    }
    let layout = layout(piece).ok_or("a peça não cabe numa folha A4")?;

    let content = doc.get_page_content_with_limit(page, MAX_CONTENT).map_err(wrong)?;
    let resources = inherited(&doc, page, b"Resources").unwrap_or_else(|| Object::Dictionary(Dictionary::new()));
    let form = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Form",
            "BBox" => Object::Array(media.iter().map(|v| real(*v)).collect()),
            "Resources" => resources,
        },
        content,
    ));

    // The pieces: each clipped to its own cell, the page centred in it.
    let (cw, ch) = (layout.cell.0 * MM, layout.cell.1 * MM);
    let centre = ((media[0] + media[2]) / 2.0, (media[1] + media[3]) / 2.0);
    let mut ops: Vec<Operation> = Vec::new();
    for r in 0..layout.rows {
        for c in 0..layout.cols {
            let (ox, oy) = layout.origin(c, r);
            let (x, y) = (ox * MM, oy * MM);
            let (cx, cy) = (x + cw / 2.0, y + ch / 2.0);
            ops.push(Operation::new("q", vec![]));
            ops.push(op("re", vec![x, y, cw, ch]));
            ops.push(Operation::new("W", vec![]));
            ops.push(Operation::new("n", vec![]));
            let matrix = if layout.rotated { vec![0.0, 1.0, -1.0, 0.0, cx + centre.1, cy - centre.0] } else { vec![1.0, 0.0, 0.0, 1.0, cx - centre.0, cy - centre.1] };
            ops.push(op("cm", matrix));
            ops.push(Operation::new("Do", vec![Object::Name(b"Fm0".to_vec())]));
            ops.push(Operation::new("Q", vec![]));
        }
    }
    // Crop marks outside the block of pieces, at every line of cut: ticks above and below each column
    // edge and to the left and right of each row edge. Spaced out, each piece also has its own edges.
    let tick = ((layout.border.0.min(layout.border.1)) - 1.0).min(3.0);
    if tick >= 0.8 {
        ops.push(op("w", vec![0.25]));
        let mut line = |x0: f64, y0: f64, x1: f64, y1: f64| {
            ops.push(op("m", vec![x0 * MM, y0 * MM]));
            ops.push(op("l", vec![x1 * MM, y1 * MM]));
            ops.push(Operation::new("S", vec![]));
        };
        let spaced = layout.gap.0 > 0.0 || layout.gap.1 > 0.0;
        let mut xs: Vec<f64> = Vec::new();
        for c in 0..layout.cols {
            xs.push(layout.origin(c, 0).0);
            if spaced || c + 1 == layout.cols {
                xs.push(layout.origin(c, 0).0 + layout.cell.0);
            }
        }
        let mut ys: Vec<f64> = Vec::new();
        for r in 0..layout.rows {
            ys.push(layout.origin(0, r).1);
            if spaced || r + 1 == layout.rows {
                ys.push(layout.origin(0, r).1 + layout.cell.1);
            }
        }
        let (bottom, top) = (layout.border.1, layout.border.1 + f64::from(layout.rows) * layout.cell.1 + f64::from(layout.rows - 1) * layout.gap.1);
        let (left, right) = (layout.border.0, layout.border.0 + f64::from(layout.cols) * layout.cell.0 + f64::from(layout.cols - 1) * layout.gap.0);
        for x in &xs {
            line(*x, bottom - 1.0, *x, bottom - 1.0 - tick);
            line(*x, top + 1.0, *x, top + 1.0 + tick);
        }
        for y in &ys {
            line(left - 1.0, *y, left - 1.0 - tick, *y);
            line(right + 1.0, *y, right + 1.0 + tick, *y);
        }
    }
    let stream = doc.add_object(Stream::new(dictionary! {}, Content { operations: ops }.encode().map_err(wrong)?));

    // A new page tree and a bare catalog: nothing of the customer's file but the drawing.
    let pages_id = doc.new_object_id();
    let sheet = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => Object::Array(vec![real(0.0), real(0.0), real(SHEET.0 * MM), real(SHEET.1 * MM)]),
        "Resources" => dictionary! { "XObject" => dictionary! { "Fm0" => form } },
        "Contents" => stream,
    });
    doc.objects.insert(pages_id, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![Object::Reference(sheet)], "Count" => 1 }));
    let root = doc.trailer.get(b"Root").and_then(Object::as_reference).map_err(wrong)?;
    doc.objects.insert(root, Object::Dictionary(dictionary! { "Type" => "Catalog", "Pages" => pages_id }));
    doc.prune_objects();
    doc.compress();
    doc.save(out).map_err(|e| e.to_string())?;
    Ok(Built { layout })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::content::Content;

    /// A one-page PDF of this size (mm), with a rectangle on it.
    fn pdf(path: &Path, w: f64, h: f64) {
        let mut doc = Document::with_version("1.5");
        let pages = doc.new_object_id();
        let ops = vec![op("re", vec![5.0, 5.0, 20.0, 20.0]), Operation::new("f", vec![])];
        let content = doc.add_object(Stream::new(dictionary! {}, Content { operations: ops }.encode().unwrap()));
        let page = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages, "Contents" => content,
            "MediaBox" => Object::Array(vec![real(0.0), real(0.0), real(w * MM), real(h * MM)]),
        });
        doc.objects.insert(pages, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![Object::Reference(page)], "Count" => 1 }));
        let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
        doc.trailer.set("Root", root);
        doc.save(path).unwrap();
    }

    #[test]
    fn the_layout_is_the_count_the_quote_charged() {
        // A business card, turned: 4 across, 3 down, side by side (the quote's count: 12 to the A4).
        let card = layout((90.0, 50.0)).unwrap();
        assert_eq!((card.cols, card.rows, card.rotated, card.per_sheet()), (4, 3, true, 12));
        assert_eq!(card.gap, (0.0, 0.0));
        assert!(!card.tight(), "5 mm of border at the sides, more above");
        // 14 × 9 cm fits more turned: 4, against 3; the space is shared out, with a mark at every corner.
        let invitation = layout((140.0, 90.0)).unwrap();
        assert_eq!((invitation.per_sheet(), invitation.rotated, invitation.cell), (4, true, (90.0, 140.0)));
        assert_eq!(invitation.gap, invitation.border);
        assert!(invitation.gap.0 >= 4.0 && !invitation.tight());
        // A6 fills the sheet to the edge: it is counted, but the owner looks first.
        let a6 = layout((105.0, 148.0)).unwrap();
        assert_eq!(a6.per_sheet(), 4);
        assert!(a6.tight());
        // Larger than the sheet: no layout.
        assert_eq!(layout((300.0, 100.0)), None);
    }

    #[test]
    fn the_sheet_holds_the_piece_as_many_times_as_it_fits() {
        let dir = std::env::temp_dir().join(format!("coucou-folha-{}-{}", std::process::id(), module_path!().replace("::", "-")));
        std::fs::create_dir_all(&dir).unwrap();
        let (source, out) = (dir.join("cartao.pdf"), dir.join("folha.pdf"));
        pdf(&source, 90.0, 50.0);
        let built = build(&source, &out, (90.0, 50.0)).unwrap();
        assert_eq!(built.layout.per_sheet(), 12);
        let doc = Document::load(&out).unwrap();
        assert_eq!(doc.get_pages().len(), 1);
        let page = *doc.get_pages().values().next().unwrap();
        let content = String::from_utf8_lossy(&doc.get_page_content(page)).into_owned();
        assert_eq!(content.matches("/Fm0 Do").count(), 12, "{content}");
        assert!(content.contains("
S
"), "crop marks: {content}");
        let media = media_box(&doc, page).unwrap();
        assert!(((media[2] / MM) - 210.0).abs() < 0.01 && ((media[3] / MM) - 297.0).abs() < 0.01);
        // The size is told as "width × height" in either order: the file's own shape rules.
        assert_eq!(build(&source, &out, (50.0, 90.0)).unwrap().layout.per_sheet(), 12);
        // A page smaller than the piece is not built.
        assert!(build(&source, &out, (120.0, 70.0)).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}
