//! A bounded, read-only reader for the tables of a SQLite 3 file held in memory: table b-trees,
//! records and overflow pages, from the public file format description. No SQL, indexes, or
//! write-ahead log.

use std::collections::HashSet;

use craft::sqlite::{
    PayloadKind, btree_cell_offset, decode_signed_be_int, local_payload_len, page_size_from_raw, parse_btree_page_header, read_varint, serial_type_len,
    split_record, usable_page_size,
};

/// Most rows read from one table.
const MAX_ROWS: usize = 20_000;
/// Most columns a table may declare (SQLite's own default limit).
const MAX_COLUMNS: usize = 2_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Int(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

/// The wanted columns of one row, in the order they were asked for. `None` is a missing column or
/// an empty (NULL) value.
#[derive(Debug)]
pub struct Row(Vec<Option<Value>>);

impl Row {
    pub fn get(&self, i: usize) -> Option<&Value> {
        self.0.get(i)?.as_ref()
    }
    pub fn int(&self, i: usize) -> Option<i64> {
        match self.get(i)? {
            Value::Int(v) => Some(*v),
            // The bounds are exact powers of two; a NaN fails both.
            Value::Real(v) if *v >= -9_223_372_036_854_775_808.0 && *v < 9_223_372_036_854_775_808.0 => Some(*v as i64),
            _ => None,
        }
    }
    pub fn num(&self, i: usize) -> Option<f64> {
        match self.get(i)? {
            Value::Int(v) => Some(*v as f64),
            Value::Real(v) if v.is_finite() => Some(*v),
            _ => None,
        }
    }
    pub fn text(&self, i: usize) -> Option<&str> {
        match self.get(i)? {
            Value::Text(t) => Some(t),
            _ => None,
        }
    }
    pub fn blob(&self, i: usize) -> Option<&[u8]> {
        match self.get(i)? {
            Value::Blob(b) => Some(b),
            _ => None,
        }
    }
}

#[derive(Debug)]
struct Table {
    name: String,
    root: u32,
    columns: Vec<Column>,
}

#[derive(Debug, PartialEq)]
struct Column {
    name: String,
    /// `INTEGER PRIMARY KEY`: the record stores NULL and the row's key is the value.
    is_key: bool,
}

pub struct Db<'a> {
    bytes: &'a [u8],
    page: usize,
    usable: u32,
    tables: Vec<Table>,
}

const DAMAGED: &str = "the database in the file is damaged";

fn damaged<E>(_: E) -> String {
    DAMAGED.to_string()
}

impl<'a> Db<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Self, String> {
        let header = bytes.get(..100).filter(|h| h.starts_with(b"SQLite format 3\0")).ok_or("the file is not a database")?;
        let at = |i: usize| header.get(i).copied().unwrap_or(0);
        let page = page_size_from_raw(u16::from_be_bytes([at(16), at(17)])).map_err(damaged)?;
        let usable = usable_page_size(page, at(20)).map_err(damaged)?;
        // 1 is UTF-8; 0 is a database that never held a table.
        if u32::from_be_bytes([at(56), at(57), at(58), at(59)]) > 1 {
            return Err("the database in the file does not use UTF-8".into());
        }
        let mut db = Db { bytes, page: page as usize, usable, tables: Vec::new() };
        let schema = Table {
            name: String::new(),
            root: 1,
            columns: ["type", "name", "tbl_name", "rootpage", "sql"].map(|n| Column { name: n.into(), is_key: false }).into(),
        };
        for row in db.read(&schema, &["type", "name", "rootpage", "sql"])? {
            if row.text(0) != Some("table") {
                continue;
            }
            // A virtual table has no root page.
            let (Some(name), Some(root), Some(sql)) = (row.text(1), row.int(2).and_then(|r| u32::try_from(r).ok()).filter(|r| *r > 0), row.text(3)) else {
                continue;
            };
            db.tables.push(Table { name: name.to_string(), root, columns: columns(sql) });
        }
        Ok(db)
    }

    pub fn has(&self, table: &str) -> bool {
        self.table(table).is_some()
    }

    fn table(&self, name: &str) -> Option<&Table> {
        self.tables.iter().find(|t| t.name.eq_ignore_ascii_case(name))
    }

    /// The `wanted` columns of every row, in key order. An unknown table has no rows.
    pub fn rows(&self, table: &str, wanted: &[&str]) -> Result<Vec<Row>, String> {
        self.table(table).map_or(Ok(Vec::new()), |t| self.read(t, wanted))
    }

    fn page(&self, number: u32) -> Result<&'a [u8], String> {
        let start = (number as usize).checked_sub(1).and_then(|n| n.checked_mul(self.page)).ok_or(DAMAGED)?;
        let end = start.checked_add(self.usable as usize).ok_or(DAMAGED)?;
        Ok(self.bytes.get(start..end).ok_or(DAMAGED)?)
    }

    fn read(&self, table: &Table, wanted: &[&str]) -> Result<Vec<Row>, String> {
        let picks: Vec<Option<usize>> = wanted.iter().map(|w| table.columns.iter().position(|c| c.name.eq_ignore_ascii_case(w))).collect();
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        // Real payloads never add up to more than the file, whatever its cells claim.
        let mut budget = self.bytes.len();
        let mut stack = vec![table.root];
        while let Some(number) = stack.pop() {
            if !seen.insert(number) {
                return Err(DAMAGED.into());
            }
            let page = self.page(number)?;
            let header = parse_btree_page_header(page, number == 1).map_err(damaged)?;
            match header.kind {
                0x05 => {
                    let mut children = Vec::with_capacity(header.cells + 1);
                    for i in 0..header.cells {
                        children.push(be32(page, btree_cell_offset(page, &header, i).map_err(damaged)?).ok_or(DAMAGED)?);
                    }
                    children.push(be32(page, header.header_offset + 8).ok_or(DAMAGED)?);
                    stack.extend(children.into_iter().rev());
                }
                0x0d => {
                    for i in 0..header.cells {
                        if out.len() >= MAX_ROWS {
                            return Err(format!("a table has more than {MAX_ROWS} rows"));
                        }
                        let cell = page.get(btree_cell_offset(page, &header, i).map_err(damaged)?..).ok_or(DAMAGED)?;
                        let (length, n) = read_varint(cell).map_err(damaged)?;
                        let cell = cell.get(n..).ok_or(DAMAGED)?;
                        let (key, n) = read_varint(cell).map_err(damaged)?;
                        let payload = self.payload(cell.get(n..).ok_or(DAMAGED)?, length, &mut budget)?;
                        out.push(record(&payload, key as i64, &table.columns, &picks)?);
                    }
                }
                _ => return Err(DAMAGED.into()),
            }
        }
        Ok(out)
    }

    /// A cell's whole payload: the part in the page, then the chain of overflow pages.
    fn payload(&self, cell: &[u8], length: u64, budget: &mut usize) -> Result<Vec<u8>, String> {
        let total = usize::try_from(length).map_err(damaged)?;
        *budget = budget.checked_sub(total).ok_or(DAMAGED)?;
        let local = local_payload_len(self.usable, length, PayloadKind::TableLeaf).ok_or(DAMAGED)? as usize;
        let mut out = cell.get(..local).ok_or(DAMAGED)?.to_vec();
        let mut next = if local < total { be32(cell, local).ok_or(DAMAGED)? } else { 0 };
        // Each turn adds at least one byte, so a chain that loops still ends.
        while out.len() < total {
            let page = self.page(next)?;
            next = be32(page, 0).ok_or(DAMAGED)?;
            let data = page.get(4..).ok_or(DAMAGED)?;
            out.extend_from_slice(data.get(..data.len().min(total - out.len())).ok_or(DAMAGED)?);
        }
        Ok(out)
    }
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at.checked_add(4)?)?.try_into().ok().map(u32::from_be_bytes)
}

fn record(payload: &[u8], key: i64, columns: &[Column], picks: &[Option<usize>]) -> Result<Row, String> {
    let (mut types, body) = split_record(payload).map_err(damaged)?;
    let mut row = vec![None; picks.len()];
    let (mut at, mut index) = (0usize, 0usize);
    while !types.is_empty() && index < columns.len() {
        let (kind, n) = read_varint(types).map_err(damaged)?;
        types = types.get(n..).ok_or(DAMAGED)?;
        let end = usize::try_from(serial_type_len(kind).map_err(damaged)?).ok().and_then(|l| at.checked_add(l)).ok_or(DAMAGED)?;
        let bytes = body.get(at..end).ok_or(DAMAGED)?;
        for (slot, _) in row.iter_mut().zip(picks).filter(|(_, p)| **p == Some(index)) {
            *slot = match kind {
                0 => columns.get(index).filter(|c| c.is_key).map(|_| Value::Int(key)),
                1..=6 => Some(Value::Int(decode_signed_be_int(bytes).map_err(damaged)?)),
                7 => Some(Value::Real(f64::from_be_bytes(bytes.try_into().map_err(damaged)?))),
                8 => Some(Value::Int(0)),
                9 => Some(Value::Int(1)),
                k if k % 2 == 0 => Some(Value::Blob(bytes.to_vec())),
                _ => Some(Value::Text(String::from_utf8_lossy(bytes).into_owned())),
            };
        }
        at = end;
        index += 1;
    }
    Ok(Row(row))
}

/// The column names in a `CREATE TABLE` statement.
fn columns(sql: &str) -> Vec<Column> {
    let Some((_, body)) = sql.split_once('(') else { return Vec::new() };
    let mut out = Vec::new();
    let (mut depth, mut quote, mut def) = (0usize, None, String::new());
    for c in body.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None => match c {
                '"' | '\'' | '`' => quote = Some(c),
                '[' => quote = Some(']'),
                '(' => depth += 1,
                ')' if depth == 0 => break,
                ')' => depth -= 1,
                ',' if depth == 0 => {
                    out.extend(column(&def));
                    def.clear();
                    if out.len() >= MAX_COLUMNS {
                        return out;
                    }
                    continue;
                }
                _ => {}
            },
        }
        def.push(c);
    }
    out.extend(column(&def));
    out
}

/// One definition's name, or `None` for a table constraint.
fn column(def: &str) -> Option<Column> {
    let def = def.trim();
    let (name, rest) = match def.chars().next()? {
        open @ ('"' | '\'' | '`' | '[') => def.get(1..)?.split_once(if open == '[' { ']' } else { open })?,
        // A constraint's list can follow its keyword without a space.
        _ => def.split_at(def.find(|c: char| c.is_whitespace() || c == '(').unwrap_or(def.len())),
    };
    if !def.starts_with(['"', '\'', '`', '[']) && ["CONSTRAINT", "PRIMARY", "UNIQUE", "CHECK", "FOREIGN"].iter().any(|k| name.eq_ignore_ascii_case(k)) {
        return None;
    }
    let mut words = rest.split_whitespace().map(str::to_ascii_uppercase);
    let is_key = words.next().as_deref() == Some("INTEGER") && words.next().as_deref() == Some("PRIMARY");
    Some(Column { name: name.to_string(), is_key })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(sql: &str) -> Vec<(String, bool)> {
        columns(sql).into_iter().map(|c| (c.name, c.is_key)).collect()
    }

    #[test]
    fn column_names_come_from_the_create_statement() {
        assert_eq!(
            names(r#"CREATE TABLE "a"(id INTEGER PRIMARY KEY AUTOINCREMENT, "odd, name" TEXT, [b c] DECIMAL(10, 2), plain, PRIMARY KEY (id), UNIQUE(plain))"#),
            [("id", true), ("odd, name", false), ("b c", false), ("plain", false)].map(|(n, k)| (n.to_string(), k))
        );
        assert!(names("CREATE TABLE").is_empty());
        assert!(names("CREATE TABLE a(").is_empty());
    }
}
