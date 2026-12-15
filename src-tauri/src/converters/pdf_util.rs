//! Helpers shared by every converter that edits PDFs with lopdf.
//!
//! lopdf writes its cross-reference table from `Document::max_id`, and that
//! field is NOT updated by `doc.objects.insert(..)`. Forgetting it produces
//! files most readers reject, so new objects always go through `add_object` /
//! `new_object_id`, and every document is saved through [`save`] or [`to_bytes`].

use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use std::collections::{HashMap, HashSet};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

pub const MAX_BYTES: usize = 500 * 1024 * 1024;

/// Load a PDF for editing. Encrypted files are refused: lopdf cannot decrypt
/// them, and editing the ciphertext silently produces blank or garbled pages.
pub fn load(data: &[u8]) -> Res<Document> {
    if data.len() > MAX_BYTES {
        return Err(format!(
            "File too large ({:.0} MB). MorphPDF handles files up to 500 MB.",
            data.len() as f64 / (1024.0 * 1024.0)
        )
        .into());
    }
    let doc = Document::load_mem(data)
        .map_err(|e| format!("This file could not be read as a PDF. It may be damaged. ({e})"))?;
    if doc.trailer.get(b"Encrypt").is_ok() {
        return Err("This PDF is encrypted. Remove the protection with Unlock PDF first.".into());
    }
    Ok(doc)
}

/// Drop everything unreachable, null out references to missing objects and fix
/// `max_id`. Anything deleted from the page tree is really gone afterwards.
pub fn finalize(doc: &mut Document) {
    doc.prune_objects();
    let ids: HashSet<ObjectId> = doc.objects.keys().copied().collect();
    for obj in doc.objects.values_mut() {
        null_missing(obj, &ids);
    }
    doc.max_id = doc.objects.keys().map(|id| id.0).max().unwrap_or(0);
}

pub fn save(doc: &mut Document, path: &str) -> Res<()> {
    finalize(doc);
    doc.save(path)?;
    Ok(())
}

pub fn to_bytes(doc: &mut Document) -> Res<Vec<u8>> {
    finalize(doc);
    let mut buf = Vec::new();
    doc.save_to(&mut buf)?;
    Ok(buf)
}

fn null_missing(obj: &mut Object, ids: &HashSet<ObjectId>) {
    match obj {
        Object::Reference(id) if !ids.contains(id) => *obj = Object::Null,
        Object::Array(a) => a.iter_mut().for_each(|o| null_missing(o, ids)),
        Object::Dictionary(d) => null_missing_dict(d, ids),
        Object::Stream(s) => null_missing_dict(&mut s.dict, ids),
        _ => {}
    }
}

fn null_missing_dict(dict: &mut Dictionary, ids: &HashSet<ObjectId>) {
    for (key, value) in dict.iter_mut() {
        null_missing(value, ids);
        // Readers expect these lists to hold real entries only.
        if matches!(key.as_slice(), b"Kids" | b"Fields" | b"Annots") {
            if let Object::Array(a) = value {
                a.retain(|o| !matches!(o, Object::Null));
            }
        }
    }
}

/// Follow references until a real object is reached.
pub fn resolve<'a>(doc: &'a Document, mut obj: &'a Object) -> Option<&'a Object> {
    for _ in 0..16 {
        match obj {
            Object::Reference(id) => obj = doc.objects.get(id)?,
            _ => return Some(obj),
        }
    }
    None
}

pub fn resolve_dict(doc: &Document, obj: &Object) -> Option<Dictionary> {
    match resolve(doc, obj)? {
        Object::Dictionary(d) => Some(d.clone()),
        _ => None,
    }
}

/// Look up a page attribute, walking up the page tree for inherited ones.
pub fn inherited(doc: &Document, page_id: ObjectId, key: &[u8]) -> Option<Object> {
    let mut id = page_id;
    for _ in 0..64 {
        let dict = match doc.objects.get(&id)? {
            Object::Dictionary(d) => d,
            _ => return None,
        };
        if let Some(v) = dict.get(key).ok().and_then(|v| resolve(doc, v)) {
            if !matches!(v, Object::Null) {
                return Some(v.clone());
            }
        }
        id = dict.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

fn number(doc: &Document, o: &Object) -> Option<f64> {
    match resolve(doc, o)? {
        Object::Integer(n) => Some(*n as f64),
        Object::Real(n) => Some(*n as f64),
        _ => None,
    }
}

/// A page box normalised to (x, y, width, height).
fn page_box(doc: &Document, page_id: ObjectId, key: &[u8]) -> Option<[f64; 4]> {
    let Object::Array(a) = inherited(doc, page_id, key)? else { return None };
    if a.len() < 4 {
        return None;
    }
    let n: Vec<f64> = a.iter().take(4).filter_map(|o| number(doc, o)).collect();
    if n.len() < 4 {
        return None;
    }
    let (x, y) = (n[0].min(n[2]), n[1].min(n[3]));
    let (w, h) = ((n[2] - n[0]).abs(), (n[3] - n[1]).abs());
    (w > 0.0 && h > 0.0).then_some([x, y, w, h])
}

pub fn media_box(doc: &Document, page_id: ObjectId) -> [f64; 4] {
    page_box(doc, page_id, b"MediaBox").unwrap_or([0.0, 0.0, 612.0, 792.0])
}

/// The visible area: the crop box limited to the media box.
pub fn visible_box(doc: &Document, page_id: ObjectId) -> [f64; 4] {
    let m = media_box(doc, page_id);
    let Some(c) = page_box(doc, page_id, b"CropBox") else { return m };
    let x0 = c[0].max(m[0]);
    let y0 = c[1].max(m[1]);
    let x1 = (c[0] + c[2]).min(m[0] + m[2]);
    let y1 = (c[1] + c[3]).min(m[1] + m[3]);
    if x1 > x0 && y1 > y0 { [x0, y0, x1 - x0, y1 - y0] } else { m }
}

pub fn rotation(doc: &Document, page_id: ObjectId) -> i64 {
    match inherited(doc, page_id, b"Rotate") {
        Some(Object::Integer(n)) => n.rem_euclid(360) / 90 * 90,
        Some(Object::Real(n)) => (n as i64).rem_euclid(360) / 90 * 90,
        _ => 0,
    }
}

pub fn box_array(b: [f64; 4]) -> Object {
    Object::Array(
        [b[0], b[1], b[0] + b[2], b[1] + b[3]]
            .iter()
            .map(|v| Object::Real(*v as f32))
            .collect(),
    )
}

/// Page size as the reader sees it, plus the `cm` matrix that maps upright
/// coordinates (origin bottom-left of the visible page) into page space.
pub fn upright_space(doc: &Document, page_id: ObjectId) -> (f64, f64, String) {
    let [x, y, w, h] = visible_box(doc, page_id);
    match rotation(doc, page_id) {
        90 => (h, w, format!("0 1 -1 0 {:.2} {:.2} cm\n", x + w, y)),
        180 => (w, h, format!("-1 0 0 -1 {:.2} {:.2} cm\n", x + w, y + h)),
        270 => (h, w, format!("0 -1 1 0 {:.2} {:.2} cm\n", x, y + h)),
        _ => (w, h, format!("1 0 0 1 {:.2} {:.2} cm\n", x, y)),
    }
}

/// Draw `content` on top of a page without disturbing what is already there.
/// `resources` is a list of (category, name, object), e.g. ("Font", "F", id).
pub fn overlay(
    doc: &mut Document,
    page_id: ObjectId,
    resources: &[(&str, &str, ObjectId)],
    content: String,
) -> Res<()> {
    let mut res = match inherited(doc, page_id, b"Resources") {
        Some(Object::Dictionary(d)) => d,
        _ => Dictionary::new(),
    };
    for (category, name, id) in resources {
        let mut sub = res
            .get(category.as_bytes())
            .ok()
            .and_then(|o| resolve_dict(doc, o))
            .unwrap_or_default();
        sub.set(*name, Object::Reference(*id));
        res.set(*category, Object::Dictionary(sub));
    }

    let existing: Vec<Object> = {
        let page = doc.get_object(page_id)?.as_dict()?;
        match page.get(b"Contents") {
            Ok(c) => match resolve(doc, c) {
                Some(Object::Array(a)) => a.clone(),
                Some(Object::Stream(_)) => vec![c.clone()],
                _ => vec![],
            },
            Err(_) => vec![],
        }
    };

    // Wrap the original content in q/Q so a transform it leaves behind cannot
    // move or scale what we add.
    let open = doc.add_object(Stream::new(dictionary! {}, b"q\n".to_vec()));
    let ours = doc.add_object(Stream::new(dictionary! {}, format!("\nQ\nq\n{content}Q\n").into_bytes()));
    let mut contents = vec![Object::Reference(open)];
    contents.extend(existing);
    contents.push(Object::Reference(ours));

    let page = doc.get_object_mut(page_id)?.as_dict_mut()?;
    page.set("Resources", Object::Dictionary(res));
    page.set("Contents", Object::Array(contents));
    Ok(())
}

pub fn add_standard_font(doc: &mut Document, base_font: &str) -> ObjectId {
    doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => base_font,
        "Encoding" => "WinAnsiEncoding",
    })
}

/// Encode text for a WinAnsi font as a hex string, so nothing needs escaping.
pub fn win_ansi_hex(text: &str) -> Res<String> {
    let mut out = String::from("<");
    for c in text.chars() {
        let b = win_ansi(c).ok_or_else(|| {
            format!("'{c}' can't be used here. Only Latin letters, numbers and common symbols are supported.")
        })?;
        out.push_str(&format!("{b:02X}"));
    }
    out.push('>');
    Ok(out)
}

pub fn win_ansi(c: char) -> Option<u8> {
    const HIGH: [(char, u8); 27] = [
        ('€', 0x80), ('‚', 0x82), ('ƒ', 0x83), ('„', 0x84), ('…', 0x85), ('†', 0x86),
        ('‡', 0x87), ('ˆ', 0x88), ('‰', 0x89), ('Š', 0x8A), ('‹', 0x8B), ('Œ', 0x8C),
        ('Ž', 0x8E), ('‘', 0x91), ('’', 0x92), ('“', 0x93), ('”', 0x94), ('•', 0x95),
        ('–', 0x96), ('—', 0x97), ('˜', 0x98), ('™', 0x99), ('š', 0x9A), ('›', 0x9B),
        ('œ', 0x9C), ('ž', 0x9E), ('Ÿ', 0x9F),
    ];
    match c as u32 {
        0x20..=0x7E | 0xA0..=0xFF => Some(c as u32 as u8),
        _ => HIGH.iter().find(|(h, _)| *h == c).map(|(_, b)| *b),
    }
}

// ─── Copying pages between documents ─────────────────────────────────────────

fn has_type(obj: &Object, name: &[u8]) -> bool {
    let dict = match obj {
        Object::Dictionary(d) => d,
        _ => return false,
    };
    matches!(dict.get(b"Type"), Ok(Object::Name(n)) if n.as_slice() == name)
}

/// Copy pages from `src` into `dest` under the page-tree node `parent`, and
/// return the new page ids in order.
///
/// Only objects a chosen page actually uses are copied. References to pages
/// that were not chosen become null, so their content cannot tag along through
/// a link, a form field or a bookmark. A page listed twice is duplicated.
pub fn copy_pages(src: &Document, pages: &[ObjectId], dest: &mut Document, parent: ObjectId) -> Res<Vec<ObjectId>> {
    let mut map: HashMap<ObjectId, ObjectId> = HashMap::new();
    let mut out = Vec::with_capacity(pages.len());
    for old in pages {
        let new = dest.new_object_id();
        map.entry(*old).or_insert(new); // links point at the first copy
        out.push(new);
    }

    let mut queue: Vec<ObjectId> = Vec::new();
    for (old, new) in pages.iter().zip(&out) {
        let mut page = src.get_object(*old)?.as_dict()?.clone();
        for key in [&b"Parent"[..], b"StructParents", b"B", b"PieceInfo", b"Metadata", b"Thumb"] {
            page.remove(key);
        }
        // Inherited attributes live on the old page tree, which is not copied.
        page.set("Resources", inherited(src, *old, b"Resources").unwrap_or_else(|| Dictionary::new().into()));
        page.set("MediaBox", box_array(media_box(src, *old)));
        page.set("CropBox", box_array(visible_box(src, *old)));
        page.set("Rotate", Object::Integer(rotation(src, *old)));
        let mut page = Object::Dictionary(page);
        remap(&mut page, src, dest, &mut map, &mut queue);
        page.as_dict_mut()?.set("Parent", Object::Reference(parent));
        dest.objects.insert(*new, page);
    }

    while let Some(old) = queue.pop() {
        let mut obj = src.objects[&old].clone();
        // Form fields hang off a document-level form that is not copied, and
        // their parents list widgets and values from other pages.
        if let Object::Dictionary(d) = &mut obj {
            if matches!(d.get(b"Subtype"), Ok(Object::Name(n)) if n.as_slice() == b"Widget") {
                d.remove(b"Parent");
            }
            d.remove(b"StructParent");
        }
        remap(&mut obj, src, dest, &mut map, &mut queue);
        dest.objects.insert(map[&old], obj);
    }
    Ok(out)
}

fn remap(
    obj: &mut Object,
    src: &Document,
    dest: &mut Document,
    map: &mut HashMap<ObjectId, ObjectId>,
    queue: &mut Vec<ObjectId>,
) {
    match obj {
        Object::Reference(id) => {
            if let Some(new) = map.get(id) {
                *id = *new;
                return;
            }
            match src.objects.get(id) {
                Some(o)
                    if !has_type(o, b"Page")
                        && !has_type(o, b"Pages")
                        && !has_type(o, b"Catalog")
                        && !has_type(o, b"StructTreeRoot") =>
                {
                    let new = dest.new_object_id();
                    map.insert(*id, new);
                    queue.push(*id);
                    *id = new;
                }
                _ => *obj = Object::Null,
            }
        }
        Object::Array(a) => a.iter_mut().for_each(|o| remap(o, src, dest, map, queue)),
        Object::Dictionary(d) => d.iter_mut().for_each(|(_, o)| remap(o, src, dest, map, queue)),
        Object::Stream(s) => s.dict.iter_mut().for_each(|(_, o)| remap(o, src, dest, map, queue)),
        _ => {}
    }
}

/// An empty document with a catalog and page tree. Returns the page-tree id.
pub fn new_document() -> (Document, ObjectId) {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => Object::Reference(pages_id) });
    doc.trailer.set("Root", Object::Reference(catalog));
    (doc, pages_id)
}

pub fn set_pages(doc: &mut Document, pages_id: ObjectId, kids: &[ObjectId]) {
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Count" => kids.len() as i64,
            "Kids" => kids.iter().map(|id| Object::Reference(*id)).collect::<Vec<_>>(),
        }),
    );
}
