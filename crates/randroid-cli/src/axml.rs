//! Writer for Android's binary XML, enough to express an AndroidManifest.xml.

const ANDROID_NS: &str = "http://schemas.android.com/apk/res/android";

pub enum Value {
    Str(String),
    Int(u32),
    Bool(bool),
    Flags(u32),
    Ref(u32),
}

pub struct Attr {
    /// Framework resource id; `None` for un-namespaced attributes.
    pub id: Option<u32>,
    pub name: &'static str,
    pub value: Value,
}

pub struct Element {
    pub name: &'static str,
    pub attrs: Vec<Attr>,
    pub children: Vec<Element>,
}

#[derive(Default)]
struct Pool(Vec<String>);

impl Pool {
    fn get(&mut self, s: &str) -> u32 {
        match self.0.iter().position(|x| x == s) {
            Some(i) => i as u32,
            None => {
                self.0.push(s.to_owned());
                self.0.len() as u32 - 1
            }
        }
    }
}

pub(crate) fn u16le(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub(crate) fn u32le(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub(crate) fn chunk(kind: u16, header: u16, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    u16le(&mut out, kind);
    u16le(&mut out, header);
    u32le(&mut out, 8 + body.len() as u32);
    out.extend_from_slice(body);
    out
}

/// A tree node chunk: line number and comment precede the payload.
fn node(kind: u16, payload: &[u32]) -> Vec<u8> {
    let mut body = Vec::new();
    u32le(&mut body, 1);
    u32le(&mut body, u32::MAX);
    payload.iter().for_each(|v| u32le(&mut body, *v));
    chunk(kind, 16, &body)
}

fn collect_ids(e: &Element, ids: &mut Vec<(u32, &'static str)>) {
    for a in &e.attrs {
        if let Some(id) = a.id {
            if !ids.iter().any(|(x, _)| *x == id) {
                ids.push((id, a.name));
            }
        }
    }
    e.children.iter().for_each(|c| collect_ids(c, ids));
}

fn element(e: &Element, pool: &mut Pool, out: &mut Vec<u8>) {
    // The platform expects attributes ordered by resource id, plain ones last.
    let mut attrs: Vec<&Attr> = e.attrs.iter().collect();
    attrs.sort_by_key(|a| a.id.unwrap_or(u32::MAX));

    let name = pool.get(e.name);
    let mut body = Vec::new();
    u32le(&mut body, 1);
    u32le(&mut body, u32::MAX);
    u32le(&mut body, u32::MAX); // element namespace
    u32le(&mut body, name);
    u16le(&mut body, 20); // attribute start
    u16le(&mut body, 20); // attribute size
    u16le(&mut body, attrs.len() as u16);
    body.extend_from_slice(&[0; 6]); // id, class, style indexes
    for a in attrs {
        let ns = if a.id.is_some() { pool.get(ANDROID_NS) } else { u32::MAX };
        let name = pool.get(a.name);
        let (raw, kind, data) = match &a.value {
            Value::Str(s) => {
                let i = pool.get(s);
                (i, 0x03, i)
            }
            Value::Int(v) => (u32::MAX, 0x10, *v),
            Value::Bool(v) => (u32::MAX, 0x12, if *v { u32::MAX } else { 0 }),
            Value::Flags(v) => (u32::MAX, 0x11, *v),
            Value::Ref(v) => (u32::MAX, 0x01, *v),
        };
        u32le(&mut body, ns);
        u32le(&mut body, name);
        u32le(&mut body, raw);
        u16le(&mut body, 8);
        body.extend_from_slice(&[0, kind]);
        u32le(&mut body, data);
    }
    out.extend(chunk(0x0102, 16, &body));
    e.children.iter().for_each(|c| element(c, pool, out));
    out.extend(node(0x0103, &[u32::MAX, name]));
}

/// A string pool chunk, in UTF-16.
pub(crate) fn strings(all: &[String]) -> Vec<u8> {
    let mut offsets = Vec::new();
    let mut data = Vec::new();
    for s in all {
        u32le(&mut offsets, data.len() as u32);
        let units: Vec<u16> = s.encode_utf16().collect();
        u16le(&mut data, units.len() as u16);
        units.iter().for_each(|u| u16le(&mut data, *u));
        u16le(&mut data, 0);
    }
    data.resize(data.len().next_multiple_of(4), 0);
    let mut body = Vec::new();
    u32le(&mut body, all.len() as u32);
    u32le(&mut body, 0); // styles
    u32le(&mut body, 0); // flags: UTF-16
    u32le(&mut body, 28 + offsets.len() as u32);
    u32le(&mut body, 0);
    body.extend(offsets);
    body.extend(data);
    chunk(0x0001, 28, &body)
}

pub fn encode(root: &Element) -> Vec<u8> {
    // Attribute names must lead the string pool, parallel to the resource map.
    let mut ids = Vec::new();
    collect_ids(root, &mut ids);
    let mut pool = Pool(ids.iter().map(|(_, n)| n.to_string()).collect());

    let prefix = pool.get("android");
    let uri = pool.get(ANDROID_NS);
    let mut tree = node(0x0100, &[prefix, uri]);
    element(root, &mut pool, &mut tree);
    tree.extend(node(0x0101, &[prefix, uri]));

    let mut map = Vec::new();
    ids.iter().for_each(|(id, _)| u32le(&mut map, *id));

    let mut body = strings(&pool.0);
    body.extend(chunk(0x0180, 8, &map));
    body.extend(tree);
    chunk(0x0003, 8, &body)
}
