//! Writes small `.sut` files for tests. Everything in them is made up here.
#![allow(clippy::unwrap_used, clippy::panic, clippy::expect_used, reason = "test support: an impossible fixture should stop the test")]

use super::db::Value;

/// A small page, so that ordinary rows already need overflow pages.
const PAGE: usize = 512;

fn varint(mut v: u64) -> Vec<u8> {
    let mut out = vec![(v & 0x7f) as u8];
    v >>= 7;
    while v > 0 {
        out.insert(0, (v & 0x7f) as u8 | 0x80);
        v >>= 7;
    }
    out
}

fn record(values: &[Option<Value>]) -> Vec<u8> {
    let (mut types, mut body) = (Vec::new(), Vec::new());
    for v in values {
        let kind = match v {
            None => 0,
            Some(Value::Int(i)) => {
                body.extend(i.to_be_bytes());
                6
            }
            Some(Value::Real(r)) => {
                body.extend(r.to_be_bytes());
                7
            }
            Some(Value::Blob(b)) => {
                body.extend(b);
                12 + 2 * b.len() as u64
            }
            Some(Value::Text(t)) => {
                body.extend(t.as_bytes());
                13 + 2 * t.len() as u64
            }
        };
        types.extend(varint(kind));
    }
    // The header length counts itself.
    let mut head = varint(types.len() as u64 + 1);
    if head.len() > 1 {
        head = varint(types.len() as u64 + 2);
    }
    [head, types, body].concat()
}

struct Pages(Vec<Vec<u8>>);

impl Pages {
    fn add(&mut self) -> usize {
        self.0.push(vec![0; PAGE]);
        self.0.len()
    }

    /// One row, with whatever does not fit in overflow pages.
    fn cell(&mut self, key: u64, values: &[Option<Value>]) -> Vec<u8> {
        let payload = record(values);
        let local = craft::sqlite::local_payload_len(PAGE as u32, payload.len() as u64, craft::sqlite::PayloadKind::TableLeaf).unwrap() as usize;
        let mut cell = [varint(payload.len() as u64), varint(key), payload[..local].to_vec()].concat();
        let chunks: Vec<&[u8]> = payload[local..].chunks(PAGE - 4).collect();
        if !chunks.is_empty() {
            cell.extend((self.0.len() as u32 + 1).to_be_bytes());
        }
        for (i, chunk) in chunks.iter().enumerate() {
            let n = self.add();
            let next = if i + 1 < chunks.len() { n as u32 + 1 } else { 0 };
            self.0[n - 1][..4].copy_from_slice(&next.to_be_bytes());
            self.0[n - 1][4..4 + chunk.len()].copy_from_slice(chunk);
        }
        cell
    }

    /// Fill page `n` with cells; `right` makes it an interior page.
    fn fill(&mut self, n: usize, cells: &[Vec<u8>], right: Option<u32>) {
        let at = if n == 1 { 100 } else { 0 };
        let page = &mut self.0[n - 1];
        page[at] = if right.is_some() { 5 } else { 13 };
        page[at + 3..at + 5].copy_from_slice(&(cells.len() as u16).to_be_bytes());
        if let Some(r) = right {
            page[at + 8..at + 12].copy_from_slice(&r.to_be_bytes());
        }
        let (mut pointer, mut end) = (at + if right.is_some() { 12 } else { 8 }, PAGE);
        for c in cells {
            end -= c.len();
            page[end..end + c.len()].copy_from_slice(c);
            page[pointer..pointer + 2].copy_from_slice(&(end as u16).to_be_bytes());
            pointer += 2;
        }
        assert!(pointer <= end, "the fixture's rows do not fit in a page");
    }

    /// A table rooted at page `root`: one row for each leaf page, under an interior page.
    fn tree(&mut self, root: usize, rows: &[Vec<Option<Value>>]) {
        let mut leaves = Vec::new();
        for (k, row) in rows.iter().enumerate() {
            let cell = self.cell(k as u64 + 1, row);
            let leaf = self.add();
            self.fill(leaf, &[cell], None);
            leaves.push(leaf as u32);
        }
        let Some((&last, rest)) = leaves.split_last() else { return self.fill(root, &[], None) };
        let cells: Vec<Vec<u8>> = rest.iter().enumerate().map(|(k, l)| [l.to_be_bytes().to_vec(), varint(k as u64 + 1)].concat()).collect();
        self.fill(root, &cells, Some(last));
    }
}

/// A table's name, its columns and its rows, whose values are in column order.
pub type Table<'a> = (&'a str, &'a [&'a str], Vec<Vec<Option<Value>>>);

/// A database with these tables.
pub fn database(tables: &[Table]) -> Vec<u8> {
    let mut pages = Pages(vec![vec![0; PAGE]]);
    let mut schema = Vec::new();
    for (name, columns, rows) in tables {
        let root = pages.add();
        pages.tree(root, rows);
        let sql = format!("CREATE TABLE {name}(_PW_ID INTEGER PRIMARY KEY AUTOINCREMENT, {})", columns.join(", "));
        let text = |t: &str| Some(Value::Text(t.into()));
        schema.push(vec![text("table"), text(name), text(name), Some(Value::Int(root as i64)), text(&sql)]);
    }
    pages.tree(1, &schema);
    let count = pages.0.len() as u32;
    let first = &mut pages.0[0];
    first[..16].copy_from_slice(b"SQLite format 3\0");
    first[16..18].copy_from_slice(&(PAGE as u16).to_be_bytes());
    first[28..32].copy_from_slice(&count.to_be_bytes());
    first[59] = 1;
    pages.0.concat()
}

/// Packed settings: the sources, the lowest percentages for pressure, tilt, speed and random, and
/// the pressure and tilt curves (empty for none).
pub fn effector(sources: i32, lowest: [i32; 4], curves: [&[[f64; 2]]; 2]) -> Value {
    effector_up_to(100, sources, lowest, curves)
}

/// The same with the highest percentage tilt gives.
pub fn effector_up_to(highest_tilt: i32, sources: i32, lowest: [i32; 4], curves: [&[[f64; 2]]; 2]) -> Value {
    let size = |c: &[[f64; 2]]| if c.is_empty() { 0 } else { 12 + 16 * c.len() as i32 };
    let words = [44, 496, sources, lowest[0], lowest[1], lowest[2], lowest[3], 0, size(curves[0]), size(curves[1]), highest_tilt];
    let mut out: Vec<u8> = words.iter().flat_map(|w: &i32| w.to_be_bytes()).collect();
    for c in curves.iter().filter(|c| !c.is_empty()) {
        out.extend([12, c.len() as i32, 16].iter().flat_map(|w| w.to_be_bytes()));
        out.extend(c.iter().flatten().flat_map(|v| v.to_be_bytes()));
    }
    Value::Blob(out)
}

/// References to images by their paths.
pub fn references(paths: &[&str]) -> Value {
    let word = |v: usize| (v as u32).to_be_bytes().to_vec();
    let text = |t: &str| {
        let b: Vec<u8> = t.encode_utf16().flat_map(u16::to_le_bytes).collect();
        [word(b.len()), b].concat()
    };
    let mut out = [word(8), word(paths.len())].concat();
    for p in paths {
        let entry = [text(p), word(2), text("Image"), word(1), text(p), word(0)].concat();
        out.extend([word(entry.len() + 4), entry].concat());
    }
    Value::Blob(out)
}

/// An image's archive, holding a black PNG with these opacities.
pub fn archive(width: u32, height: u32, alpha: &[u8]) -> Value {
    let rgba = alpha.iter().flat_map(|a| [0, 0, 0, *a]).collect();
    let image = photocraft_codecs::Image::from_u8(width, height, photocraft_codecs::ChannelLayout::Rgba, rgba).unwrap();
    let png = photocraft_codecs::encode(&image, photocraft_codecs::Format::Png, &Default::default()).unwrap();
    archive_of("thumbnail/thumbnail.png", &png)
}

/// A tar archive with one member.
pub fn archive_of(name: &str, data: &[u8]) -> Value {
    let mut head = vec![0u8; 512];
    let mut put = |at: usize, s: &str| head[at..at + s.len()].copy_from_slice(s.as_bytes());
    put(0, name);
    put(100, "0000644\0");
    put(108, "0000000\0");
    put(116, "0000000\0");
    put(124, &format!("{:011o}\0", data.len()));
    put(136, "00000000000\0");
    put(148, "        ");
    put(156, "0");
    put(257, "ustar\x0000");
    let sum: u32 = head.iter().map(|b| u32::from(*b)).sum();
    head[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    let pad = data.len().next_multiple_of(512) - data.len();
    Value::Blob([head, data.to_vec(), vec![0; pad + 1024]].concat())
}

/// One brush of a [`sut`] file.
#[derive(Default)]
pub struct Brush<'a> {
    pub name: &'a str,
    /// The folder's name; empty for none.
    pub folder: &'a str,
    pub settings: Vec<(&'a str, Value)>,
}

/// A brush file with these brushes and images (path, archive).
pub fn sut(brushes: &[Brush], images: &[(&str, Value)]) -> Vec<u8> {
    let id = |n: usize| Some(Value::Blob([vec![7; 15], vec![n as u8]].concat()));
    let none = || Some(Value::Blob(vec![0]));
    let text = |t: &str| Some(Value::Text(t.into()));
    let mut columns = vec!["VariantID INTEGER DEFAULT NULL".to_string()];
    let mut keys: Vec<&str> = Vec::new();
    for (k, _) in brushes.iter().flat_map(|b| &b.settings) {
        if !keys.contains(k) {
            keys.push(k);
            columns.push(format!("{k} BLOB DEFAULT NULL"));
        }
    }
    let (mut nodes, mut variants) = (Vec::new(), Vec::new());
    for (i, b) in brushes.iter().enumerate() {
        let (leaf, folder) = (2 * i + 1, 2 * i + 2);
        if !b.folder.is_empty() {
            nodes.push(vec![None, id(folder), text(b.folder), None, none(), id(leaf)]);
        }
        nodes.push(vec![None, id(leaf), text(b.name), Some(Value::Int(100 + i as i64)), none(), none()]);
        let mut row = vec![None, Some(Value::Int(100 + i as i64))];
        row.extend(keys.iter().map(|k| b.settings.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone())));
        variants.push(row);
    }
    let materials = images.iter().map(|(path, data)| vec![None, text(path), Some(data.clone())]).collect();
    let columns: Vec<&str> = columns.iter().map(String::as_str).collect();
    database(&[
        ("Node", &["NodeUuid", "NodeName", "NodeVariantID", "NodeNextUuid", "NodeFirstChildUuid"], nodes),
        ("Variant", &columns, variants),
        ("MaterialFile", &["OriginalPath", "FileData"], materials),
    ])
}
