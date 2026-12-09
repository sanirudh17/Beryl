// SPDX-License-Identifier: AGPL-3.0-only
//! Re-encodes a Kiwi message from one schema into another, matching fields and enum members by
//! name. Figma's paste reads only its own field ids, so Beryl's clipboard message is re-encoded
//! with Figma's schema as OpenPencil compiles it (`figma-schema.kiwi.deflate`, MIT).

use std::sync::OnceLock;

use open_pencil_fig::kiwi::{self, DefinitionKind, Reader, Schema};

/// Figma's schema as OpenPencil compiles it from `fig.kiwi` (MIT), deflated as a `.fig` embeds it.
pub const FIGMA_SCHEMA_DEFLATED: &[u8] = include_bytes!("figma-schema.kiwi.deflate");

pub fn figma_schema() -> &'static Schema {
    static SCHEMA: OnceLock<Schema> = OnceLock::new();
    SCHEMA.get_or_init(|| {
        let raw = miniz_oxide::inflate::decompress_to_vec(FIGMA_SCHEMA_DEFLATED).expect("the embedded Figma schema inflates");
        Schema::parse(&raw).expect("the embedded Figma schema parses")
    })
}

/// A decoded value; strings keep their bytes and floats their exact bits.
#[derive(Debug, Clone, PartialEq)]
enum Value {
    Bool(bool),
    Byte(u8),
    Int(i32),
    Uint(u32),
    Float(f32),
    Str(Vec<u8>),
    U64(u64),
    Bytes(Vec<u8>),
    Array(Vec<Value>),
    Enum(String),
    Object(Vec<(String, Value)>),
}

fn bad(_: kiwi::Malformed) -> String {
    "a Kiwi message ended early or holds a value its schema does not allow".into()
}

/// `data`, a `root` message of `from`, as the same message of `to`. Fields `to` lacks are dropped.
pub fn transcode(from: &Schema, to: &Schema, root: &str, data: &[u8]) -> Result<Vec<u8>, String> {
    let src = from.definition(root).ok_or_else(|| format!("no {root} in the source schema"))?;
    let dst = to.definition(root).ok_or_else(|| format!("no {root} in the target schema"))?;
    let value = decode_def(from, src, &mut Reader::new(data))?;
    let mut out = Vec::with_capacity(data.len());
    encode_def(to, dst, &value, &mut out, root)?;
    Ok(out)
}

fn decode_typed(s: &Schema, ty: i32, is_array: bool, r: &mut Reader) -> Result<Value, String> {
    if is_array {
        let n = r.varuint().map_err(bad)? as usize;
        if ty == kiwi::BYTE {
            let mut b = Vec::with_capacity(n.min(1 << 24));
            for _ in 0..n {
                b.push(r.byte().map_err(bad)?);
            }
            return Ok(Value::Bytes(b));
        }
        let mut items = Vec::with_capacity(n.min(1 << 16));
        for _ in 0..n {
            items.push(decode_typed(s, ty, false, r)?);
        }
        return Ok(Value::Array(items));
    }
    Ok(match ty {
        kiwi::BOOL => Value::Bool(r.bool().map_err(bad)?),
        kiwi::BYTE => Value::Byte(r.byte().map_err(bad)?),
        kiwi::INT => Value::Int(r.varint().map_err(bad)?),
        kiwi::UINT => Value::Uint(r.varuint().map_err(bad)?),
        kiwi::FLOAT => Value::Float(r.float().map_err(bad)?),
        kiwi::STRING => {
            let mut b = Vec::new();
            loop {
                match r.byte().map_err(bad)? {
                    0 => break,
                    c => b.push(c),
                }
            }
            Value::Str(b)
        }
        kiwi::INT64 | kiwi::UINT64 => Value::U64(r.varuint64().map_err(bad)?),
        def if def >= 0 => decode_def(s, def as usize, r)?,
        other => return Err(format!("unknown Kiwi type {other}")),
    })
}

fn decode_def(s: &Schema, def: usize, r: &mut Reader) -> Result<Value, String> {
    let d = &s.definitions[def];
    match d.kind {
        DefinitionKind::Enum => {
            let v = r.varuint().map_err(bad)?;
            let f = d.fields.iter().find(|f| f.id == v).ok_or_else(|| format!("{} has no value {v}", d.name))?;
            Ok(Value::Enum(f.name.clone()))
        }
        DefinitionKind::Struct => {
            let mut out = Vec::with_capacity(d.fields.len());
            for f in &d.fields {
                out.push((f.name.clone(), decode_typed(s, f.ty, f.is_array, r)?));
            }
            Ok(Value::Object(out))
        }
        DefinitionKind::Message => {
            let mut out = Vec::new();
            loop {
                let id = r.varuint().map_err(bad)?;
                if id == 0 {
                    return Ok(Value::Object(out));
                }
                let f = d.fields.iter().find(|f| f.id == id).ok_or_else(|| format!("{} has no field {id}", d.name))?;
                out.push((f.name.clone(), decode_typed(s, f.ty, f.is_array, r)?));
            }
        }
    }
}

fn varuint(out: &mut Vec<u8>, v: u64) {
    let mut v = v;
    loop {
        let byte = (v & 127) as u8;
        v >>= 7;
        if v == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 128);
    }
}

fn encode_typed(s: &Schema, ty: i32, is_array: bool, value: &Value, out: &mut Vec<u8>, path: &str) -> Result<(), String> {
    if is_array {
        match value {
            Value::Bytes(b) if ty == kiwi::BYTE => {
                varuint(out, b.len() as u64);
                out.extend_from_slice(b);
            }
            Value::Array(items) => {
                varuint(out, items.len() as u64);
                for item in items {
                    encode_typed(s, ty, false, item, out, path)?;
                }
            }
            other => return Err(format!("{path}: expected an array, got {other:?}")),
        }
        return Ok(());
    }
    match (ty, value) {
        (kiwi::BOOL, Value::Bool(b)) => out.push(u8::from(*b)),
        (kiwi::BYTE, Value::Byte(b)) => out.push(*b),
        (kiwi::INT, Value::Int(v)) => varuint(out, u64::from(((v << 1) ^ (v >> 31)) as u32)),
        (kiwi::UINT, Value::Uint(v)) => varuint(out, u64::from(*v)),
        (kiwi::FLOAT, Value::Float(v)) => {
            let bits = v.to_bits();
            if (bits >> 23) & 0xff == 0 {
                out.push(0);
            } else {
                out.extend_from_slice(&bits.rotate_left(9).to_le_bytes());
            }
        }
        (kiwi::STRING, Value::Str(b)) => {
            out.extend_from_slice(b);
            out.push(0);
        }
        (kiwi::INT64 | kiwi::UINT64, Value::U64(v)) => varuint(out, *v),
        (def, _) if def >= 0 => encode_def(s, def as usize, value, out, path)?,
        (t, v) => return Err(format!("{path}: Kiwi type {t} cannot hold {v:?}")),
    }
    Ok(())
}

fn encode_def(s: &Schema, def: usize, value: &Value, out: &mut Vec<u8>, path: &str) -> Result<(), String> {
    let d = &s.definitions[def];
    match (d.kind, value) {
        (DefinitionKind::Enum, Value::Enum(name)) => {
            let f = d.fields.iter().find(|f| &f.name == name).ok_or_else(|| format!("{path}: {} has no member {name}", d.name))?;
            varuint(out, u64::from(f.id));
        }
        (DefinitionKind::Struct, Value::Object(fs)) => {
            for f in &d.fields {
                let v = fs.iter().find(|(k, _)| k == &f.name).map(|(_, v)| v).ok_or_else(|| format!("{path}: struct {} needs {}", d.name, f.name))?;
                encode_typed(s, f.ty, f.is_array, v, out, &format!("{path}.{}", f.name))?;
            }
        }
        (DefinitionKind::Message, Value::Object(fs)) => {
            for (k, v) in fs {
                // A field the target schema does not know is dropped, as Kiwi readers skip it.
                let Some(f) = d.fields.iter().find(|f| &f.name == k) else { continue };
                varuint(out, u64::from(f.id));
                encode_typed(s, f.ty, f.is_array, v, out, &format!("{path}.{k}"))?;
            }
            out.push(0);
        }
        (kind, v) => return Err(format!("{path}: a {kind:?} {} cannot hold {v:?}", d.name)),
    }
    Ok(())
}
