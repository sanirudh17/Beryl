// SPDX-License-Identifier: AGPL-3.0-only
//! Rust Kiwi binary encoder for `.fig` export and Copy for Figma (BUILD §11, D-177).
//!
//! Writes a self-describing `fig-kiwi` canvas (schema chunk + message chunk, raw deflate) matching
//! Figma's Kiwi field names and types (following OpenPencil's `packages/kiwi` and `packages/fig`
//! MIT reference, credited in NOTICE). Round-trips through `open-pencil-fig::Document::open`.

use std::collections::HashMap;
use std::io::Write;

use base64::Engine as _;
use beryl_core::scene::{BoxNode, Fill, Node, Scene, Shadow, TextRun};
use sha1::{Digest, Sha1};

const FIG_VERSION: u32 = 102;
/// The version a clipboard payload in Figma's own schema must carry for Figma to paste it.
const CLIPBOARD_VERSION: u32 = 106;

// Primitive Kiwi type codes (negative integers in binary schema).
const K_BOOL: i32 = -1;
const K_BYTE: i32 = -2;
const K_INT: i32 = -3;
const K_UINT: i32 = -4;
const K_FLOAT: i32 = -5;
const K_STRING: i32 = -6;

// Definition indices in our embedded schema (order must match `write_schema`).
const D_MESSAGE_TYPE: i32 = 0;
const D_NODE_TYPE: i32 = 1;
const D_NODE_PHASE: i32 = 2;
const D_PAINT_TYPE: i32 = 3;
const D_IMAGE_SCALE_MODE: i32 = 4;
const D_EFFECT_TYPE: i32 = 5;
const D_STROKE_ALIGN: i32 = 6;
const D_STACK_MODE: i32 = 7;
const D_STACK_JUSTIFY: i32 = 8;
const D_STACK_ALIGN: i32 = 9;
const D_STACK_WRAP: i32 = 10;
const D_NUMBER_UNITS: i32 = 11;
const D_TEXT_DECORATION: i32 = 12;
const D_GUID: i32 = 13;
const D_COLOR: i32 = 14;
const D_VECTOR: i32 = 15;
const D_MATRIX: i32 = 16;
const D_PARENT_INDEX: i32 = 17;
const D_NUMBER: i32 = 18;
const D_FONT_NAME: i32 = 19;
const D_COLOR_STOP: i32 = 20;
const D_IMAGE: i32 = 21;
const D_PAINT: i32 = 22;
const D_EFFECT: i32 = 23;
const D_TEXT_DATA: i32 = 24;
const D_BLOB: i32 = 25;
const D_VARIABLE_DATA_TYPE: i32 = 26;
const D_VARIABLE_FIELD: i32 = 27;
const D_STYLE_TYPE: i32 = 28;
const D_GUID_PATH: i32 = 29;
const D_SYMBOL_ID: i32 = 30;
const D_SLOT_CONTENT_ID: i32 = 31;
const D_PROP_REF_VALUE: i32 = 32;
const D_VARIABLE_ANY_VALUE: i32 = 33;
const D_VARIABLE_DATA: i32 = 34;
const D_VARIABLE_DATA_MAP_ENTRY: i32 = 35;
const D_VARIABLE_DATA_MAP: i32 = 36;
const D_COMPONENT_PROP_VALUE: i32 = 37;
const D_COMPONENT_PROP_ASSIGNMENT: i32 = 38;
const D_COMPONENT_PROP_DEF: i32 = 39;
const D_SYMBOL_DATA: i32 = 40;
const D_NODE_CHANGE: i32 = 41;
const D_TEXT_ALIGN_H: i32 = 43;

struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    fn new() -> Self {
        Self { buf: Vec::with_capacity(4096) }
    }

    fn byte(&mut self, b: u8) {
        self.buf.push(b);
    }

    fn bool(&mut self, v: bool) {
        self.buf.push(u8::from(v));
    }

    fn varuint(&mut self, mut v: u32) {
        loop {
            let b = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                self.buf.push(b);
                break;
            }
            self.buf.push(b | 0x80);
        }
    }

    fn varint(&mut self, v: i32) {
        let zig = ((v << 1) ^ (v >> 31)) as u32;
        self.varuint(zig);
    }

    /// Exact inverse of `open_pencil_fig::kiwi::Reader::float`.
    fn float(&mut self, v: f32) {
        let bits = v.to_bits();
        if (bits >> 23) & 0xff == 0 {
            self.buf.push(0);
        } else {
            self.buf.extend_from_slice(&bits.rotate_left(9).to_le_bytes());
        }
    }

    fn string(&mut self, s: &str) {
        for &b in s.as_bytes() {
            if b != 0 {
                self.buf.push(b);
            }
        }
        self.buf.push(0);
    }

    fn bytes_array(&mut self, data: &[u8]) {
        self.varuint(data.len() as u32);
        self.buf.extend_from_slice(data);
    }

    fn guid(&mut self, session: u32, local: u32) {
        self.varuint(session);
        self.varuint(local);
    }

    fn color(&mut self, c: [f32; 4]) {
        self.float(c[0]);
        self.float(c[1]);
        self.float(c[2]);
        self.float(c[3]);
    }

    fn vector(&mut self, x: f32, y: f32) {
        self.float(x);
        self.float(y);
    }

    fn matrix(&mut self, m: [f32; 6]) {
        for v in m {
            self.float(v);
        }
    }
}

fn write_def(w: &mut Writer, name: &str, kind: u8, fields: &[(&str, i32, bool, u32)]) {
    w.string(name);
    w.byte(kind);
    w.varuint(fields.len() as u32);
    for &(fname, ty, is_arr, id) in fields {
        w.string(fname);
        w.varint(ty);
        w.byte(u8::from(is_arr));
        w.varuint(id);
    }
}

/// Builds the binary Kiwi schema for Beryl's `.fig` / clipboard output.
fn encode_schema() -> Vec<u8> {
    let mut w = Writer::new();
    w.varuint(44); // definitions count

    // 0: MessageType (enum = 0)
    write_def(&mut w, "MessageType", 0, &[("JOIN_START", 0, false, 0), ("NODE_CHANGES", 0, false, 1)]);
    // 1: NodeType
    write_def(
        &mut w,
        "NodeType",
        0,
        &[
            ("NONE", 0, false, 0),
            ("DOCUMENT", 0, false, 1),
            ("CANVAS", 0, false, 2),
            ("GROUP", 0, false, 3),
            ("FRAME", 0, false, 4),
            ("VECTOR", 0, false, 6),
            ("RECTANGLE", 0, false, 10),
            ("ROUNDED_RECTANGLE", 0, false, 12),
            ("TEXT", 0, false, 13),
            ("SYMBOL", 0, false, 15),
            ("INSTANCE", 0, false, 16),
            ("VARIABLE", 0, false, 29),
            ("VARIABLE_SET", 0, false, 30),
        ],
    );
    // 2: NodePhase
    write_def(&mut w, "NodePhase", 0, &[("CREATED", 0, false, 0), ("REMOVED", 0, false, 1)]);
    // 3: PaintType
    write_def(
        &mut w,
        "PaintType",
        0,
        &[
            ("SOLID", 0, false, 0),
            ("GRADIENT_LINEAR", 0, false, 1),
            ("GRADIENT_RADIAL", 0, false, 2),
            ("GRADIENT_ANGULAR", 0, false, 3),
            ("IMAGE", 0, false, 5),
        ],
    );
    // 4: ImageScaleMode
    write_def(
        &mut w,
        "ImageScaleMode",
        0,
        &[("STRETCH", 0, false, 0), ("FIT", 0, false, 1), ("FILL", 0, false, 2), ("TILE", 0, false, 3)],
    );
    // 5: EffectType
    write_def(
        &mut w,
        "EffectType",
        0,
        &[
            ("INNER_SHADOW", 0, false, 0),
            ("DROP_SHADOW", 0, false, 1),
            ("FOREGROUND_BLUR", 0, false, 2),
            ("BACKGROUND_BLUR", 0, false, 3),
        ],
    );
    // 6: StrokeAlign
    write_def(
        &mut w,
        "StrokeAlign",
        0,
        &[("CENTER", 0, false, 0), ("INSIDE", 0, false, 1), ("OUTSIDE", 0, false, 2)],
    );
    // 7: StackMode
    write_def(
        &mut w,
        "StackMode",
        0,
        &[("NONE", 0, false, 0), ("HORIZONTAL", 0, false, 1), ("VERTICAL", 0, false, 2)],
    );
    // 8: StackJustify
    write_def(
        &mut w,
        "StackJustify",
        0,
        &[
            ("MIN", 0, false, 0),
            ("CENTER", 0, false, 1),
            ("MAX", 0, false, 2),
            ("SPACE_EVENLY", 0, false, 3),
            ("SPACE_BETWEEN", 0, false, 4),
            ("SPACE_AROUND", 0, false, 5),
        ],
    );
    // 9: StackAlign
    write_def(
        &mut w,
        "StackAlign",
        0,
        &[("MIN", 0, false, 0), ("CENTER", 0, false, 1), ("MAX", 0, false, 2), ("BASELINE", 0, false, 3)],
    );
    // 10: StackWrap
    write_def(&mut w, "StackWrap", 0, &[("NO_WRAP", 0, false, 0), ("WRAP", 0, false, 1)]);
    // 11: NumberUnits
    write_def(&mut w, "NumberUnits", 0, &[("RAW", 0, false, 0), ("PIXELS", 0, false, 1), ("PERCENT", 0, false, 2)]);
    // 12: TextDecoration
    write_def(
        &mut w,
        "TextDecoration",
        0,
        &[("NONE", 0, false, 0), ("UNDERLINE", 0, false, 1), ("STRIKETHROUGH", 0, false, 2)],
    );

    // 13: GUID (struct = 1)
    write_def(&mut w, "GUID", 1, &[("sessionID", K_UINT, false, 1), ("localID", K_UINT, false, 2)]);
    // 14: Color
    write_def(
        &mut w,
        "Color",
        1,
        &[("r", K_FLOAT, false, 1), ("g", K_FLOAT, false, 2), ("b", K_FLOAT, false, 3), ("a", K_FLOAT, false, 4)],
    );
    // 15: Vector
    write_def(&mut w, "Vector", 1, &[("x", K_FLOAT, false, 1), ("y", K_FLOAT, false, 2)]);
    // 16: Matrix
    write_def(
        &mut w,
        "Matrix",
        1,
        &[
            ("m00", K_FLOAT, false, 1),
            ("m01", K_FLOAT, false, 2),
            ("m02", K_FLOAT, false, 3),
            ("m10", K_FLOAT, false, 4),
            ("m11", K_FLOAT, false, 5),
            ("m12", K_FLOAT, false, 6),
        ],
    );
    // 17: ParentIndex
    write_def(&mut w, "ParentIndex", 1, &[("guid", D_GUID, false, 1), ("position", K_STRING, false, 2)]);
    // 18: Number
    write_def(&mut w, "Number", 1, &[("value", K_FLOAT, false, 1), ("units", D_NUMBER_UNITS, false, 2)]);
    // 19: FontName
    write_def(
        &mut w,
        "FontName",
        1,
        &[("family", K_STRING, false, 1), ("style", K_STRING, false, 2), ("postscript", K_STRING, false, 3)],
    );
    // 20: ColorStop
    write_def(&mut w, "ColorStop", 1, &[("color", D_COLOR, false, 1), ("position", K_FLOAT, false, 2)]);

    // 21: Image (message = 2)
    write_def(
        &mut w,
        "Image",
        2,
        &[("hash", K_BYTE, true, 1), ("name", K_STRING, false, 2), ("dataBlob", K_UINT, false, 3)],
    );
    // 22: Paint (message = 2)
    write_def(
        &mut w,
        "Paint",
        2,
        &[
            ("type", D_PAINT_TYPE, false, 1),
            ("color", D_COLOR, false, 2),
            ("opacity", K_FLOAT, false, 3),
            ("visible", K_BOOL, false, 4),
            ("stops", D_COLOR_STOP, true, 6),
            ("transform", D_MATRIX, false, 7),
            ("image", D_IMAGE, false, 8),
            ("imageScaleMode", D_IMAGE_SCALE_MODE, false, 10),
        ],
    );
    // 23: Effect (message = 2)
    write_def(
        &mut w,
        "Effect",
        2,
        &[
            ("type", D_EFFECT_TYPE, false, 1),
            ("color", D_COLOR, false, 2),
            ("offset", D_VECTOR, false, 3),
            ("radius", K_FLOAT, false, 4),
            ("visible", K_BOOL, false, 5),
            ("spread", K_FLOAT, false, 7),
        ],
    );
    // 24: TextData (message = 2)
    write_def(&mut w, "TextData", 2, &[("characters", K_STRING, false, 1)]);
    // 25: Blob (struct = 1)
    write_def(&mut w, "Blob", 1, &[("bytes", K_BYTE, true, 1)]);
    // 26: VariableDataType (enum = 0)
    write_def(&mut w, "VariableDataType", 0, &[("BOOLEAN", 0, false, 0), ("STRING", 0, false, 2), ("PROP_REF", 0, false, 6)]);
    // 27: VariableField (enum = 0)
    write_def(
        &mut w,
        "VariableField",
        0,
        &[
            ("VISIBLE", 0, false, 12),
            ("OVERRIDDEN_SYMBOL_ID", 0, false, 17),
            ("TEXT_DATA", 0, false, 26),
            ("SLOT_CONTENT_ID", 0, false, 57),
        ],
    );
    // 28: StyleType (enum = 0)
    write_def(&mut w, "StyleType", 0, &[("NONE", 0, false, 0), ("FILL", 0, false, 1), ("STROKE", 0, false, 2), ("TEXT", 0, false, 3), ("EFFECT", 0, false, 4)]);
    // 29: GUIDPath (struct = 1)
    write_def(&mut w, "GUIDPath", 1, &[("guids", D_GUID, true, 1)]);
    // 30: SymbolId (message = 2)
    write_def(&mut w, "SymbolId", 2, &[("guid", D_GUID, false, 1)]);
    // 31: SlotContentId (message = 2)
    write_def(&mut w, "SlotContentId", 2, &[("guid", D_GUID, false, 1)]);
    // 32: PropRefValue (message = 2)
    write_def(&mut w, "PropRefValue", 2, &[("defId", D_GUID, false, 1)]);
    // 33: VariableAnyValue (message = 2)
    write_def(
        &mut w,
        "VariableAnyValue",
        2,
        &[
            ("boolValue", K_BOOL, false, 1),
            ("textValue", K_STRING, false, 2),
            ("textDataValue", D_TEXT_DATA, false, 3),
            ("symbolIdValue", D_SYMBOL_ID, false, 4),
            ("slotContentIdValue", D_SLOT_CONTENT_ID, false, 5),
            ("propRefValue", D_PROP_REF_VALUE, false, 6),
        ],
    );
    // 34: VariableData (message = 2)
    write_def(&mut w, "VariableData", 2, &[("value", D_VARIABLE_ANY_VALUE, false, 1), ("dataType", D_VARIABLE_DATA_TYPE, false, 2)]);
    // 35: VariableDataMapEntry (message = 2)
    write_def(&mut w, "VariableDataMapEntry", 2, &[("variableData", D_VARIABLE_DATA, false, 1), ("variableField", D_VARIABLE_FIELD, false, 2)]);
    // 36: VariableDataMap (message = 2)
    write_def(&mut w, "VariableDataMap", 2, &[("entries", D_VARIABLE_DATA_MAP_ENTRY, true, 1)]);
    // 37: ComponentPropValue (message = 2)
    write_def(&mut w, "ComponentPropValue", 2, &[("boolValue", K_BOOL, false, 1), ("textValue", D_TEXT_DATA, false, 2), ("guidValue", D_GUID, false, 3)]);
    // 38: ComponentPropAssignment (message = 2)
    write_def(&mut w, "ComponentPropAssignment", 2, &[("defID", D_GUID, false, 1), ("value", D_COMPONENT_PROP_VALUE, false, 2), ("varValue", D_VARIABLE_DATA, false, 3)]);
    // 39: ComponentPropDef (message = 2)
    write_def(&mut w, "ComponentPropDef", 2, &[("id", D_GUID, false, 1), ("initialValue", D_COMPONENT_PROP_VALUE, false, 2), ("parentPropDefId", D_GUID, false, 3), ("varValue", D_VARIABLE_DATA, false, 4)]);
    // 40: SymbolData (message = 2)
    write_def(&mut w, "SymbolData", 2, &[("symbolID", D_GUID, false, 1), ("symbolOverrides", D_NODE_CHANGE, true, 2), ("uniformScaleFactor", K_FLOAT, false, 3)]);

    // 41: NodeChange (message = 2)
    write_def(
        &mut w,
        "NodeChange",
        2,
        &[
            ("guid", D_GUID, false, 1),
            ("phase", D_NODE_PHASE, false, 2),
            ("parentIndex", D_PARENT_INDEX, false, 3),
            ("type", D_NODE_TYPE, false, 4),
            ("name", K_STRING, false, 5),
            ("visible", K_BOOL, false, 6),
            ("opacity", K_FLOAT, false, 8),
            ("size", D_VECTOR, false, 11),
            ("transform", D_MATRIX, false, 12),
            ("frameMaskDisabled", K_BOOL, false, 14),
            ("cornerRadius", K_FLOAT, false, 21),
            ("strokeWeight", K_FLOAT, false, 26),
            ("strokeAlign", D_STROKE_ALIGN, false, 27),
            ("fillPaints", D_PAINT, true, 38),
            ("strokePaints", D_PAINT, true, 39),
            ("effects", D_EFFECT, true, 40),
            ("fontSize", K_FLOAT, false, 50),
            ("fontName", D_FONT_NAME, false, 52),
            ("textData", D_TEXT_DATA, false, 53),
            ("letterSpacing", D_NUMBER, false, 54),
            ("textDecoration", D_TEXT_DECORATION, false, 55),
            ("textAlignHorizontal", D_TEXT_ALIGN_H, false, 56),
            ("lineHeight", D_NUMBER, false, 57),
            ("rectangleTopLeftCornerRadius", K_FLOAT, false, 60),
            ("rectangleTopRightCornerRadius", K_FLOAT, false, 61),
            ("rectangleBottomLeftCornerRadius", K_FLOAT, false, 62),
            ("rectangleBottomRightCornerRadius", K_FLOAT, false, 63),
            ("rectangleCornerRadiiIndependent", K_BOOL, false, 64),
            ("stackMode", D_STACK_MODE, false, 70),
            ("stackSpacing", K_FLOAT, false, 71),
            ("stackHorizontalPadding", K_FLOAT, false, 72),
            ("stackVerticalPadding", K_FLOAT, false, 73),
            ("stackPaddingRight", K_FLOAT, false, 74),
            ("stackPaddingBottom", K_FLOAT, false, 75),
            ("stackPrimaryAlignItems", D_STACK_JUSTIFY, false, 76),
            ("stackCounterAlignItems", D_STACK_ALIGN, false, 77),
            ("stackWrap", D_STACK_WRAP, false, 78),
            ("overrideKey", D_GUID, false, 80),
            ("symbolData", D_SYMBOL_DATA, false, 81),
            ("componentPropAssignments", D_COMPONENT_PROP_ASSIGNMENT, true, 82),
            ("componentPropDefs", D_COMPONENT_PROP_DEF, true, 83),
            ("parameterConsumptionMap", D_VARIABLE_DATA_MAP, false, 84),
            ("derivedSymbolData", D_NODE_CHANGE, true, 85),
            ("guidPath", D_GUID_PATH, false, 86),
            ("overriddenSymbolID", D_GUID, false, 87),
            ("isSlotContent", K_BOOL, false, 88),
            ("isStateGroup", K_BOOL, false, 89),
            ("key", K_STRING, false, 90),
            ("version", K_STRING, false, 91),
            ("styleType", D_STYLE_TYPE, false, 92),
            ("isSoftDeleted", K_BOOL, false, 93),
        ],
    );

    // 42: Message (message = 2)
    write_def(
        &mut w,
        "Message",
        2,
        &[
            ("type", D_MESSAGE_TYPE, false, 1),
            ("sessionID", K_UINT, false, 2),
            ("ackID", K_UINT, false, 3),
            ("nodeChanges", D_NODE_CHANGE, true, 4),
            ("blobs", D_BLOB, true, 6),
            ("pasteID", K_INT, false, 12),
            ("pasteFileKey", K_STRING, false, 13),
        ],
    );

    // 43: TextAlignHorizontal (enum)
    write_def(&mut w, "TextAlignHorizontal", 0, &[("LEFT", 0, false, 0), ("CENTER", 0, false, 1), ("RIGHT", 0, false, 2), ("JUSTIFIED", 0, false, 3)]);

    w.buf
}

struct FigNode {
    guid: (u32, u32),
    parent: Option<((u32, u32), String)>,
    ty: u32,
    name: String,
    visible: bool,
    opacity: Option<f32>,
    size: Option<(f32, f32)>,
    transform: [f32; 6],
    clip: bool,
    radius: Option<[f32; 4]>,
    fills: Vec<FigPaint>,
    strokes: Vec<FigPaint>,
    stroke_weight: Option<f32>,
    effects: Vec<FigEffect>,
    text: Option<FigText>,
    stack: Option<FigStack>,
}

enum FigPaint {
    Solid([f32; 4]),
    Linear { angle: f32, stops: Vec<([f32; 4], f32)> },
    Radial { stops: Vec<([f32; 4], f32)> },
    Image { hash: Vec<u8>, name: String, blob_idx: u32, scale_mode: u32 },
}

struct FigEffect {
    ty: u32,
    color: [f32; 4],
    offset: (f32, f32),
    radius: f32,
    spread: f32,
}

struct FigText {
    characters: String,
    family: String,
    style: String,
    size: f32,
    letter_spacing: Option<f32>,
    decoration: u32,
    /// Figma TextAlignHorizontal: 0 left, 1 centre, 2 right, 3 justified.
    align: u32,
    /// Line height in pixels, when the page set one.
    line_height: Option<f32>,
}

struct FigStack {
    mode: u32,
    gap: f32,
    pad: [f32; 4], // top, right, bottom, left
    justify: u32,
    align: u32,
    wrap: bool,
}

struct EncodeCtx {
    next_local: u32,
    nodes: Vec<FigNode>,
    blobs: Vec<Vec<u8>>,
    images: HashMap<String, Vec<u8>>,
}

impl EncodeCtx {
    fn new() -> Self {
        Self { next_local: 2, nodes: Vec::new(), blobs: Vec::new(), images: HashMap::new() }
    }

    fn alloc_guid(&mut self) -> (u32, u32) {
        let id = self.next_local;
        self.next_local += 1;
        (1, id)
    }

    fn add_image_data_url(&mut self, data_url: &str, name: &str) -> Option<(Vec<u8>, u32)> {
        let (_, b64) = data_url.split_once(",")?;
        let raw = base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok()?;
        // Figma finds an image only under the SHA-1 of its bytes; under any other name it waits
        // for an image that never arrives and the import hangs.
        let hash: Vec<u8> = Sha1::digest(&raw).to_vec();
        let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
        self.images.entry(hex).or_insert_with(|| raw.clone());
        let blob_idx = self.blobs.len() as u32;
        self.blobs.push(raw);
        let _ = name;
        Some((hash, blob_idx))
    }

    fn push_scene_node(&mut self, node: &Node, parent: (u32, u32), parent_origin: (f64, f64), idx: usize) {
        let pos = fractional_pos(idx);
        match node {
            Node::Box(b) => self.push_box(b, parent, parent_origin, pos, false),
            Node::Text(t) => self.push_text(t, parent, parent_origin, pos, 0),
            Node::Img(img) => {
                let mut fills = Vec::new();
                if let Some(src) = img.src.as_deref()
                    && let Some((hash, blob_idx)) = self.add_image_data_url(src, img.name.as_deref().unwrap_or("Image"))
                {
                    let sm = match img.fit.as_deref() {
                        Some("contain") => 1,
                        _ => 2,
                    };
                    fills.push(FigPaint::Image {
                        hash,
                        name: img.name.clone().unwrap_or_else(|| "Image".into()),
                        blob_idx,
                        scale_mode: sm,
                    });
                }
                let guid = self.alloc_guid();
                self.nodes.push(FigNode {
                    guid,
                    parent: Some((parent, pos)),
                    ty: 10, // RECTANGLE
                    name: img.name.clone().unwrap_or_else(|| "Image".into()),
                    visible: true,
                    opacity: img.opacity.map(|v| v as f32),
                    size: Some((img.r.w.max(1.0) as f32, img.r.h.max(1.0) as f32)),
                    transform: [1.0, 0.0, (img.r.x - parent_origin.0) as f32, 0.0, 1.0, (img.r.y - parent_origin.1) as f32],
                    clip: false,
                    radius: img.radius.map(|r| [r[0] as f32, r[1] as f32, r[2] as f32, r[3] as f32]),
                    fills,
                    strokes: Vec::new(),
                    stroke_weight: None,
                    effects: Vec::new(),
                    text: None,
                    stack: None,
                });
            }
            Node::Raster(r) => {
                let mut fills = Vec::new();
                if let Some(src) = r.src.as_deref()
                    && let Some((hash, blob_idx)) = self.add_image_data_url(src, r.name.as_deref().unwrap_or("Layer"))
                {
                    fills.push(FigPaint::Image {
                        hash,
                        name: r.name.clone().unwrap_or_else(|| "Layer".into()),
                        blob_idx,
                        scale_mode: 2,
                    });
                }
                let guid = self.alloc_guid();
                self.nodes.push(FigNode {
                    guid,
                    parent: Some((parent, pos)),
                    ty: 10,
                    name: r.name.clone().unwrap_or_else(|| "Layer".into()),
                    visible: true,
                    opacity: r.opacity.map(|v| v as f32),
                    size: Some((r.r.w.max(1.0) as f32, r.r.h.max(1.0) as f32)),
                    transform: [1.0, 0.0, (r.r.x - parent_origin.0) as f32, 0.0, 1.0, (r.r.y - parent_origin.1) as f32],
                    clip: false,
                    radius: None,
                    fills,
                    strokes: Vec::new(),
                    stroke_weight: None,
                    effects: Vec::new(),
                    text: None,
                    stack: None,
                });
            }
            Node::Svg(svg) => {
                let guid = self.alloc_guid();
                let mut fills = Vec::new();
                if let Some(col) = svg.color.as_deref().and_then(parse_css_color) {
                    fills.push(FigPaint::Solid(col));
                }
                self.nodes.push(FigNode {
                    guid,
                    parent: Some((parent, pos)),
                    ty: 6, // VECTOR
                    name: svg.name.clone().unwrap_or_else(|| "Vector".into()),
                    visible: true,
                    opacity: svg.opacity.map(|v| v as f32),
                    size: Some((svg.r.w.max(1.0) as f32, svg.r.h.max(1.0) as f32)),
                    transform: [1.0, 0.0, (svg.r.x - parent_origin.0) as f32, 0.0, 1.0, (svg.r.y - parent_origin.1) as f32],
                    clip: false,
                    radius: None,
                    fills,
                    strokes: Vec::new(),
                    stroke_weight: None,
                    effects: Vec::new(),
                    text: None,
                    stack: None,
                });
            }
        }
    }

    fn push_box(&mut self, b: &BoxNode, parent: (u32, u32), parent_origin: (f64, f64), pos: String, is_top_frame: bool) {
        let guid = self.alloc_guid();
        let mut fills = Vec::new();
        if let Some(bg) = b.bg.as_deref().and_then(parse_css_color)
            && bg[3] > 0.0
        {
            fills.push(FigPaint::Solid(bg));
        }
        for f in &b.fills {
            match f {
                Fill::Linear { angle, stops } => {
                    let s: Vec<_> = stops
                        .iter()
                        .filter_map(|st| Some((parse_css_color(&st.c)?, st.p as f32)))
                        .collect();
                    if !s.is_empty() {
                        fills.push(FigPaint::Linear { angle: *angle as f32, stops: s });
                    }
                }
                Fill::Radial { stops, .. } => {
                    let s: Vec<_> = stops
                        .iter()
                        .filter_map(|st| Some((parse_css_color(&st.c)?, st.p as f32)))
                        .collect();
                    if !s.is_empty() {
                        fills.push(FigPaint::Radial { stops: s });
                    }
                }
                Fill::Image { src, size, .. } => {
                    if let Some((hash, blob_idx)) = self.add_image_data_url(src, b.name.as_deref().unwrap_or("Fill")) {
                        let sm = if size == "contain" { 1 } else { 2 };
                        fills.push(FigPaint::Image {
                            hash,
                            name: b.name.clone().unwrap_or_else(|| "Fill".into()),
                            blob_idx,
                            scale_mode: sm,
                        });
                    }
                }
            }
        }

        let mut strokes = Vec::new();
        let mut stroke_weight = None;
        if let Some(bd) = &b.border {
            let max_w = bd.w.iter().copied().fold(0.0f64, f64::max);
            if max_w > 0.0
                && let Some(c) = bd.c.iter().find_map(|s| parse_css_color(s))
            {
                strokes.push(FigPaint::Solid(c));
                stroke_weight = Some(max_w as f32);
            }
        }

        let mut effects = Vec::new();
        if let Some(shs) = &b.shadow {
            for sh in shs {
                if let Some(e) = map_shadow(sh) {
                    effects.push(e);
                }
            }
        }

        let stack = b.layout.as_ref().and_then(|l| {
            if l.kind != "flex" {
                return None;
            }
            let mode = if l.dir.starts_with("row") { 1 } else { 2 };
            let justify = match l.justify.as_str() {
                "center" => 1,
                "flex-end" | "end" => 2,
                "space-between" => 4,
                "space-around" => 5,
                "space-evenly" => 3,
                _ => 0,
            };
            let align = match l.align.as_str() {
                "center" => 1,
                "flex-end" | "end" => 2,
                "baseline" => 3,
                _ => 0,
            };
            Some(FigStack {
                mode,
                gap: l.gap as f32,
                pad: [l.pad[0] as f32, l.pad[1] as f32, l.pad[2] as f32, l.pad[3] as f32],
                justify,
                align,
                wrap: l.wrap.unwrap_or(false),
            })
        });

        let ty = if is_top_frame || !b.kids.is_empty() || stack.is_some() { 4 } else { 10 };
        let x = if is_top_frame { parent_origin.0 } else { b.r.x - parent_origin.0 };
        let y = if is_top_frame { parent_origin.1 } else { b.r.y - parent_origin.1 };

        self.nodes.push(FigNode {
            guid,
            parent: Some((parent, pos)),
            ty,
            name: b.name.clone().unwrap_or_else(|| if is_top_frame { "Frame".into() } else { "Box".into() }),
            visible: true,
            opacity: b.opacity.map(|v| v as f32),
            size: Some((b.r.w.max(1.0) as f32, b.r.h.max(1.0) as f32)),
            transform: [1.0, 0.0, x as f32, 0.0, 1.0, y as f32],
            clip: b.clip,
            radius: b.radius.map(|r| [r[0] as f32, r[1] as f32, r[2] as f32, r[3] as f32]),
            fills,
            strokes,
            stroke_weight,
            effects,
            text: None,
            stack,
        });

        // A paragraph arrives as one run per rendered line; Figma gets it back as one text layer.
        let mut i = 0;
        let mut order = 0;
        while i < b.kids.len() {
            if let Node::Text(first) = &b.kids[i] {
                let mut lines = vec![first];
                while let Some(Node::Text(next)) = b.kids.get(i + lines.len()) {
                    if !continues_paragraph(lines[lines.len() - 1], next) {
                        break;
                    }
                    lines.push(next);
                }
                i += lines.len();
                let (merged, align) = merge_lines(&lines);
                self.push_text(&merged, guid, (b.r.x, b.r.y), fractional_pos(order), align);
            } else {
                self.push_scene_node(&b.kids[i], guid, (b.r.x, b.r.y), order);
                i += 1;
            }
            order += 1;
        }
    }

    fn push_text(&mut self, t: &TextRun, parent: (u32, u32), parent_origin: (f64, f64), pos: String, align: u32) {
        let guid = self.alloc_guid();
        let mut fills = Vec::new();
        if let Some(c) = parse_css_color(&t.color) {
            fills.push(FigPaint::Solid(c));
        }
        let family = t
            .family
            .split(',')
            .next()
            .unwrap_or("Inter")
            .trim()
            .trim_matches(['"', '\''])
            .to_owned();
        let style = weight_to_style(t.weight, t.italic);
        let deco = match t.deco.as_deref() {
            Some(s) if s.contains("underline") => 1,
            Some(s) if s.contains("line-through") => 2,
            _ => 0,
        };
        let label: String = t.text.chars().take(32).collect();
        self.nodes.push(FigNode {
            guid,
            parent: Some((parent, pos)),
            ty: 13, // TEXT
            name: if label.trim().is_empty() { "Text".into() } else { label },
            visible: true,
            opacity: None,
            size: Some((t.w.max(1.0) as f32, t.h.max(1.0) as f32)),
            transform: [1.0, 0.0, (t.x - parent_origin.0) as f32, 0.0, 1.0, (t.y - parent_origin.1) as f32],
            clip: false,
            radius: None,
            fills,
            strokes: Vec::new(),
            stroke_weight: None,
            effects: Vec::new(),
            text: Some(FigText {
                characters: t.text.clone(),
                family,
                style,
                size: t.size.max(1.0) as f32,
                letter_spacing: t.ls.map(|v| v as f32),
                decoration: deco,
                align,
                line_height: t.lh.filter(|v| *v > 0.0).map(|v| v as f32),
            }),
            stack: None,
        });
    }
}

/// Whether `next` is the following line of the paragraph `prev` ends: same style, directly below.
fn continues_paragraph(prev: &TextRun, next: &TextRun) -> bool {
    // The scene says which lines are one paragraph; older scenes are read from their layout.
    if let (Some(a), Some(b)) = (prev.para, next.para) {
        return a == b;
    }
    let same = prev.family == next.family
        && prev.size == next.size
        && prev.weight == next.weight
        && prev.italic == next.italic
        && prev.color == next.color
        && prev.ls == next.ls
        && prev.deco == next.deco;
    let gap = next.y - (prev.y + prev.h);
    same && next.y > prev.y + prev.h * 0.5 && gap < prev.h * 0.75
}

/// One run spanning `lines`, joined with spaces so Figma rewraps it, and its alignment
/// (0 left, 1 centre, 2 right) from where the lines' edges line up.
fn merge_lines(lines: &[&TextRun]) -> (TextRun, u32) {
    let first = lines[0];
    if lines.len() == 1 {
        return (first.clone(), 0);
    }
    let left = lines.iter().map(|l| l.x).fold(f64::MAX, f64::min);
    let right = lines.iter().map(|l| l.x + l.w).fold(f64::MIN, f64::max);
    let bottom = lines.iter().map(|l| l.y + l.h).fold(f64::MIN, f64::max);
    let lefts_line_up = lines.iter().all(|l| (l.x - left).abs() < 1.0);
    let rights_line_up = lines.iter().all(|l| (l.x + l.w - right).abs() < 1.0);
    let guessed = if lefts_line_up { 0 } else if rights_line_up { 2 } else { 1 };
    let align = match first.align.as_deref() {
        Some("center") => 1,
        Some("right") => 2,
        Some("justify") => 3,
        Some(_) => 0,
        None => guessed,
    };
    let text = lines.iter().map(|l| l.text.trim_end()).collect::<Vec<_>>().join(" ");
    // A little extra width so Figma's metrics do not wrap the longest line early.
    // Wrap where the page wrapped: the element's content box when the scene knows it.
    let (x, w) = first.box_.map_or((left, right - left + 2.0), |b| (b.x, b.w));
    let run = TextRun { text, x, y: first.y, w, h: bottom - first.y, ..first.clone() };
    (run, align)
}

fn write_paint(w: &mut Writer, p: &FigPaint) {
    match p {
        FigPaint::Solid(c) => {
            w.varuint(1); w.varuint(0); // type = SOLID
            w.varuint(2); w.color(*c);
            w.varuint(3); w.float(c[3]);
            w.varuint(4); w.bool(true);
            w.byte(0);
        }
        FigPaint::Linear { angle, stops } => {
            w.varuint(1); w.varuint(1); // GRADIENT_LINEAR
            w.varuint(3); w.float(1.0);
            w.varuint(4); w.bool(true);
            w.varuint(6);
            w.varuint(stops.len() as u32);
            for (c, pos) in stops {
                w.color(*c);
                w.float(*pos);
            }
            let rad = (*angle - 90.0).to_radians();
            let (sin, cos) = rad.sin_cos();
            w.varuint(7);
            w.matrix([cos, sin, 0.5 - 0.5 * cos - 0.5 * sin, -sin, cos, 0.5 + 0.5 * sin - 0.5 * cos]);
            w.byte(0);
        }
        FigPaint::Radial { stops } => {
            w.varuint(1); w.varuint(2); // GRADIENT_RADIAL
            w.varuint(3); w.float(1.0);
            w.varuint(4); w.bool(true);
            w.varuint(6);
            w.varuint(stops.len() as u32);
            for (c, pos) in stops {
                w.color(*c);
                w.float(*pos);
            }
            w.byte(0);
        }
        FigPaint::Image { hash, name, blob_idx, scale_mode } => {
            w.varuint(1); w.varuint(5); // IMAGE
            w.varuint(3); w.float(1.0);
            w.varuint(4); w.bool(true);
            w.varuint(8); // image message
            w.varuint(1); w.bytes_array(hash);
            w.varuint(2); w.string(name);
            w.varuint(3); w.varuint(*blob_idx);
            w.byte(0);
            w.varuint(10); w.varuint(*scale_mode);
            w.byte(0);
        }
    }
}

fn write_node(w: &mut Writer, n: &FigNode) {
    w.varuint(1); w.guid(n.guid.0, n.guid.1);
    w.varuint(2); w.varuint(0); // phase = CREATED
    if let Some((pg, pos)) = &n.parent {
        w.varuint(3); w.guid(pg.0, pg.1); w.string(pos);
    }
    w.varuint(4); w.varuint(n.ty);
    w.varuint(5); w.string(&n.name);
    w.varuint(6); w.bool(n.visible);
    if let Some(op) = n.opacity {
        w.varuint(8); w.float(op);
    }
    if let Some((sx, sy)) = n.size {
        w.varuint(11); w.vector(sx, sy);
    }
    w.varuint(12); w.matrix(n.transform);
    if !n.clip && n.ty == 4 {
        w.varuint(14); w.bool(true); // frameMaskDisabled = true when not clipping
    }
    if let Some(r) = n.radius {
        let uniform = (r[0] - r[1]).abs() < 0.01 && (r[0] - r[2]).abs() < 0.01 && (r[0] - r[3]).abs() < 0.01;
        if uniform {
            if r[0] > 0.0 {
                w.varuint(21); w.float(r[0]);
            }
        } else {
            w.varuint(60); w.float(r[0]);
            w.varuint(61); w.float(r[1]);
            w.varuint(62); w.float(r[3]);
            w.varuint(63); w.float(r[2]);
            w.varuint(64); w.bool(true);
        }
    }
    if let Some(sw) = n.stroke_weight {
        w.varuint(26); w.float(sw);
        w.varuint(27); w.varuint(1); // INSIDE
    }
    if !n.fills.is_empty() {
        w.varuint(38);
        w.varuint(n.fills.len() as u32);
        for p in &n.fills {
            write_paint(w, p);
        }
    }
    if !n.strokes.is_empty() {
        w.varuint(39);
        w.varuint(n.strokes.len() as u32);
        for p in &n.strokes {
            write_paint(w, p);
        }
    }
    if !n.effects.is_empty() {
        w.varuint(40);
        w.varuint(n.effects.len() as u32);
        for e in &n.effects {
            w.varuint(1); w.varuint(e.ty);
            w.varuint(2); w.color(e.color);
            w.varuint(3); w.vector(e.offset.0, e.offset.1);
            w.varuint(4); w.float(e.radius);
            w.varuint(5); w.bool(true);
            w.varuint(7); w.float(e.spread);
            w.byte(0);
        }
    }
    if let Some(t) = &n.text {
        w.varuint(50); w.float(t.size);
        w.varuint(52); w.string(&t.family); w.string(&t.style); w.string("");
        w.varuint(53); w.varuint(1); w.string(&t.characters); w.byte(0);
        if let Some(ls) = t.letter_spacing {
            w.varuint(54); w.float(ls); w.varuint(1); // PIXELS
        }
        if t.decoration != 0 {
            w.varuint(55); w.varuint(t.decoration);
        }
        if t.align != 0 {
            w.varuint(56); w.varuint(t.align);
        }
        if let Some(lh) = t.line_height {
            w.varuint(57); w.float(lh); w.varuint(1); // PIXELS
        }
    }
    if let Some(st) = &n.stack {
        w.varuint(70); w.varuint(st.mode);
        w.varuint(71); w.float(st.gap);
        w.varuint(72); w.float(st.pad[3]); // left
        w.varuint(73); w.float(st.pad[0]); // top
        w.varuint(74); w.float(st.pad[1]); // right
        w.varuint(75); w.float(st.pad[2]); // bottom
        w.varuint(76); w.varuint(st.justify);
        w.varuint(77); w.varuint(st.align);
        if st.wrap {
            w.varuint(78); w.varuint(1);
        }
    }
    w.byte(0);
}

fn encode_canvas(ctx: &EncodeCtx, paste_id: Option<i32>) -> Vec<u8> {
    let schema = encode_schema();
    let mut msg = Writer::new();
    msg.varuint(1); msg.varuint(1); // MessageType::NODE_CHANGES
    msg.varuint(2); msg.varuint(0); // sessionID
    msg.varuint(3); msg.varuint(0); // ackID
    msg.varuint(4);
    msg.varuint(ctx.nodes.len() as u32);
    for n in &ctx.nodes {
        write_node(&mut msg, n);
    }
    if !ctx.blobs.is_empty() {
        msg.varuint(6);
        msg.varuint(ctx.blobs.len() as u32);
        for b in &ctx.blobs {
            msg.bytes_array(b);
        }
    }
    if let Some(pid) = paste_id {
        msg.varuint(12); msg.varint(pid);
        msg.varuint(13); msg.string("beryl");
    }
    msg.byte(0);

    // Figma's paste reads only its own field ids (a .fig carries its schema and is read by name),
    // so the clipboard message is re-encoded with Figma's schema and the version it pastes from.
    let mut version = FIG_VERSION;
    let mut schema_deflated = miniz_oxide::deflate::compress_to_vec(&schema, 6);
    let mut body = msg.buf;
    if paste_id.is_some() {
        let ours = open_pencil_fig::kiwi::Schema::parse(&schema).expect("Beryl's schema parses");
        match super::kiwi_write::transcode(&ours, super::kiwi_write::figma_schema(), "Message", &body) {
            Ok(figma) => {
                body = figma;
                schema_deflated = super::kiwi_write::FIGMA_SCHEMA_DEFLATED.to_vec();
                version = CLIPBOARD_VERSION;
            }
            Err(e) => tracing::warn!("Copy for Figma kept Beryl's schema: {e}"),
        }
    }
    let msg_deflated = miniz_oxide::deflate::compress_to_vec(&body, 6);

    let mut out = Vec::with_capacity(20 + schema_deflated.len() + msg_deflated.len());
    out.extend_from_slice(b"fig-kiwi");
    out.extend_from_slice(&version.to_le_bytes());
    out.extend_from_slice(&(schema_deflated.len() as u32).to_le_bytes());
    out.extend_from_slice(&schema_deflated);
    out.extend_from_slice(&(msg_deflated.len() as u32).to_le_bytes());
    out.extend_from_slice(&msg_deflated);
    out
}

fn build_ctx(frames: &[(String, Scene)]) -> EncodeCtx {
    let mut ctx = EncodeCtx::new();
    // 0:0 Document
    ctx.nodes.push(FigNode {
        guid: (0, 0),
        parent: None,
        ty: 1, // DOCUMENT
        name: "Document".into(),
        visible: true,
        opacity: None,
        size: None,
        transform: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        clip: false,
        radius: None,
        fills: Vec::new(),
        strokes: Vec::new(),
        stroke_weight: None,
        effects: Vec::new(),
        text: None,
        stack: None,
    });
    // 0:1 Canvas ("Page 1")
    ctx.nodes.push(FigNode {
        guid: (0, 1),
        parent: Some(((0, 0), "!".into())),
        ty: 2, // CANVAS
        name: "Page 1".into(),
        visible: true,
        opacity: None,
        size: None,
        transform: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        clip: false,
        radius: None,
        fills: Vec::new(),
        strokes: Vec::new(),
        stroke_weight: None,
        effects: Vec::new(),
        text: None,
        stack: None,
    });

    let mut cursor_x = 0.0;
    for (idx, (name, scene)) in frames.iter().enumerate() {
        let pos = fractional_pos(idx);
        if let Some(Node::Box(root)) = &scene.scene {
            let mut root_box = (**root).clone();
            if root_box.name.as_deref().is_none_or(str::is_empty) {
                root_box.name = Some(name.clone());
            }
            ctx.push_box(&root_box, (0, 1), (cursor_x, 0.0), pos, true);
        } else {
            let guid = ctx.alloc_guid();
            ctx.nodes.push(FigNode {
                guid,
                parent: Some(((0, 1), pos)),
                ty: 4,
                name: name.clone(),
                visible: true,
                opacity: None,
                size: Some((scene.w.max(1.0) as f32, scene.h.max(1.0) as f32)),
                transform: [1.0, 0.0, cursor_x as f32, 0.0, 1.0, 0.0],
                clip: true,
                radius: None,
                fills: vec![FigPaint::Solid([1.0, 1.0, 1.0, 1.0])],
                strokes: Vec::new(),
                stroke_weight: None,
                effects: Vec::new(),
                text: None,
                stack: None,
            });
        }
        cursor_x += scene.w + 120.0;
    }
    ctx
}

/// Encodes rendered Beryl scenes into a zipped `.fig` archive (`canvas.fig`, `meta.json`, `images/*`).
/// `thumbnail` is a PNG of the first frame; a plain one stands in when it is `None` or unreadable.
pub fn encode_fig_archive(frames: &[(String, Scene)], thumbnail: Option<Vec<u8>>) -> Result<Vec<u8>, String> {
    let ctx = build_ctx(frames);
    let canvas = encode_canvas(&ctx, None);
    // Figma refuses a .fig without thumbnail.png ("Internal error during import"); any PNG will do.
    let (thumb, tw, th) = thumbnail
        .and_then(|png| image::load_from_memory_with_format(&png, image::ImageFormat::Png).ok().map(|img| (png, img.width(), img.height())))
        .unwrap_or_else(plain_thumbnail);

    let mut cur = std::io::Cursor::new(Vec::new());
    {
        let mut zw = zip::ZipWriter::new(&mut cur);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zw.start_file("canvas.fig", opts).map_err(|e| e.to_string())?;
        zw.write_all(&canvas).map_err(|e| e.to_string())?;

        let meta = serde_json::json!({
            "client_meta": {
                "background_color": { "r": 0.94, "g": 0.945, "b": 0.953, "a": 1.0 },
                "thumbnail_size": { "width": tw, "height": th },
                "render_coordinates": { "x": 0, "y": 0, "width": tw, "height": th }
            },
            "file_name": frames.first().map(|(n, _)| n.as_str()).unwrap_or("Beryl Export"),
            "exported_at": "2026-12-09T00:00:00Z",
        });
        zw.start_file("meta.json", opts).map_err(|e| e.to_string())?;
        zw.write_all(meta.to_string().as_bytes()).map_err(|e| e.to_string())?;

        zw.start_file("thumbnail.png", opts).map_err(|e| e.to_string())?;
        zw.write_all(&thumb).map_err(|e| e.to_string())?;

        for (hex, bytes) in &ctx.images {
            zw.start_file(format!("images/{hex}"), opts).map_err(|e| e.to_string())?;
            zw.write_all(bytes).map_err(|e| e.to_string())?;
        }
        zw.finish().map_err(|e| e.to_string())?;
    }
    Ok(cur.into_inner())
}

/// A 400x300 PNG in the export's background colour, for when no frame could be rendered.
fn plain_thumbnail() -> (Vec<u8>, u32, u32) {
    let (w, h) = (400, 300);
    let img = image::RgbImage::from_pixel(w, h, image::Rgb([240, 241, 243]));
    let mut png = Vec::new();
    let _ = img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png);
    (png, w, h)
}

/// Encodes rendered Beryl scenes into Figma's clipboard HTML (`(figmeta)` + `(figma)`).
pub fn encode_figma_clipboard(frames: &[(String, Scene)]) -> String {
    let ctx = build_ctx(frames);
    let paste_id: i32 = rand::random::<i32>().abs().max(1);
    let canvas = encode_canvas(&ctx, Some(paste_id));
    let meta_json = serde_json::json!({
        "fileKey": "beryl",
        "pasteID": paste_id,
        "dataType": "scene",
    })
    .to_string();
    let meta_b64 = base64::engine::general_purpose::STANDARD.encode(meta_json.as_bytes());
    let fig_b64 = base64::engine::general_purpose::STANDARD.encode(&canvas);
    format!(
        "<meta charset='utf-8'><span data-metadata=\"<!--(figmeta){meta_b64}(/figmeta)-->\"></span><span data-buffer=\"<!--(figma){fig_b64}(/figma)-->\"></span>"
    )
}

fn fractional_pos(idx: usize) -> String {
    // Simple lexicographically sorted printable ASCII position strings.
    format!("a{idx:05}")
}

fn map_shadow(sh: &Shadow) -> Option<FigEffect> {
    let col = parse_css_color(&sh.c)?;
    Some(FigEffect {
        ty: if sh.inset == Some(true) { 0 } else { 1 },
        color: col,
        offset: (sh.x as f32, sh.y as f32),
        radius: sh.blur as f32,
        spread: sh.spread as f32,
    })
}

fn weight_to_style(weight: f64, italic: bool) -> String {
    let w = match weight.round() as i32 {
        ..=150 => "Thin",
        151..=250 => "ExtraLight",
        251..=350 => "Light",
        351..=450 => "Regular",
        451..=550 => "Medium",
        551..=650 => "SemiBold",
        651..=750 => "Bold",
        751..=850 => "ExtraBold",
        _ => "Black",
    };
    if italic {
        if w == "Regular" { "Italic".into() } else { format!("{w} Italic") }
    } else {
        w.into()
    }
}

/// Parses `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb(...)`, `rgba(...)` into normalized `[r, g, b, a]`.
pub fn parse_css_color(s: &str) -> Option<[f32; 4]> {
    let s = s.trim();
    if let Some(hex) = s.strip_prefix('#') {
        let bytes: Vec<u8> = match hex.len() {
            3 => hex
                .chars()
                .map(|c| u8::from_str_radix(&format!("{c}{c}"), 16).ok())
                .collect::<Option<_>>()?,
            6 => (0..3)
                .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok())
                .collect::<Option<_>>()?,
            8 => (0..4)
                .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok())
                .collect::<Option<_>>()?,
            _ => return None,
        };
        let r = f32::from(bytes[0]) / 255.0;
        let g = f32::from(bytes[1]) / 255.0;
        let b = f32::from(bytes[2]) / 255.0;
        let a = bytes.get(3).map_or(1.0, |v| f32::from(*v) / 255.0);
        return Some([r, g, b, a]);
    }
    if let Some(inner) = s
        .strip_prefix("rgba(")
        .or_else(|| s.strip_prefix("rgb("))
        .and_then(|x| x.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner
            .split([',', '/'])
            .flat_map(|p| p.split_whitespace())
            .filter(|p| !p.is_empty())
            .collect();
        if parts.len() >= 3 {
            let r = parts[0].parse::<f32>().ok()? / 255.0;
            let g = parts[1].parse::<f32>().ok()? / 255.0;
            let b = parts[2].parse::<f32>().ok()? / 255.0;
            let a = parts.get(3).and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
            return Some([r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0), a.clamp(0.0, 1.0)]);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::figma::map::{import_fig_bytes, parse_clipboard_html};
    use beryl_core::scene::{Layout, Rect};
    use open_pencil_fig::Document;

    #[test]
    fn images_are_named_by_the_sha1_figma_looks_them_up_by() {
        let mut ctx = EncodeCtx::new();
        // "abc" as a data URL; its SHA-1 is the standard test vector.
        let (hash, _) = ctx.add_image_data_url("data:image/png;base64,YWJj", "Layer").unwrap();
        let hex = "a9993e364706816aba3e25717850c26c9cd0d89d";
        assert_eq!(hash.iter().map(|b| format!("{b:02x}")).collect::<String>(), hex);
        assert!(ctx.images.contains_key(hex));
    }

    fn sample_scene(extra_children: usize) -> Scene {
        let mut kids = vec![
            Node::Text(TextRun {
                text: "Hello Figma".into(),
                x: 24.0,
                y: 24.0,
                w: 220.0,
                h: 32.0,
                base: 48.0,
                family: "Inter, sans-serif".into(),
                size: 24.0,
                weight: 600.0,
                italic: false,
                color: "#111315".into(),
                ls: Some(-0.4),
                deco: None,
                ..Default::default()
            }),
        ];
        for i in 0..extra_children {
            kids.push(Node::Box(Box::new(BoxNode {
                r: Rect { x: 24.0, y: 72.0 + (i as f64) * 20.0, w: 120.0, h: 16.0 },
                name: Some(format!("Row {i}")),
                bg: Some("#2068cb".into()),
                radius: Some([6.0, 6.0, 6.0, 6.0]),
                ..Default::default()
            })));
        }
        Scene {
            w: 400.0,
            h: 300.0,
            truncated: false,
            scene: Some(Node::Box(Box::new(BoxNode {
                r: Rect { x: 0.0, y: 0.0, w: 400.0, h: 300.0 },
                name: Some("Card".into()),
                bg: Some("#ffffff".into()),
                radius: Some([12.0, 12.0, 12.0, 12.0]),
                clip: true,
                layout: Some(Layout {
                    kind: "flex".into(),
                    dir: "column".into(),
                    wrap: Some(false),
                    gap: 16.0,
                    col_gap: 0.0,
                    pad: [24.0, 24.0, 24.0, 24.0],
                    justify: "flex-start".into(),
                    align: "stretch".into(),
                    cols: None,
                }),
                kids,
                ..Default::default()
            }))),
        }
    }

    #[test]
    fn encodes_and_round_trips_fig_archive_and_clipboard() {
        let frames = vec![("Card".into(), sample_scene(2))];
        let zip_bytes = encode_fig_archive(&frames, None).unwrap();
        let doc = Document::open(&zip_bytes).unwrap();
        assert_eq!(doc.version, FIG_VERSION);
        assert_eq!(doc.index.pages.len(), 1);
        let exp = doc.expand_page(0).unwrap();
        let props = doc.properties(&exp).unwrap();
        let names: Vec<String> = exp
            .occurrences
            .keys()
            .filter_map(|occ| props.of(occ).ok()?.name().cloned())
            .collect();
        assert!(names.iter().any(|n| n == "Card"), "names: {names:?}");
        assert!(names.iter().any(|n| n == "Hello Figma"), "names: {names:?}");

        // Clipboard HTML round-trip
        let html = encode_figma_clipboard(&frames);
        let clip = parse_clipboard_html(&html).unwrap();
        let clip_doc = Document::open(&clip.bytes).unwrap();
        assert_eq!(clip_doc.index.pages.len(), 1);
        // Figma pastes only its own schema: the message was re-encoded, not left in Beryl's.
        assert_eq!(clip_doc.version, CLIPBOARD_VERSION);
        assert_eq!(&clip.bytes[16..16 + 8], &super::super::kiwi_write::FIGMA_SCHEMA_DEFLATED[..8]);
    }

    #[test]
    fn a_wrapped_paragraph_becomes_one_text_layer_with_its_alignment() {
        let line = |text: &str, x: f64, y: f64, w: f64| TextRun { text: text.into(), x, y, w, h: 20.0, size: 16.0, family: "Inter".into(), weight: 400.0, color: "#000".into(), ..Default::default() };
        let right = [line("Right-aligned body copy", 0.0, 0.0, 200.0), line("wraps here.", 120.0, 22.0, 80.0)];
        assert!(continues_paragraph(&right[0], &right[1]));
        let (run, align) = merge_lines(&[&right[0], &right[1]]);
        assert_eq!((run.text.as_str(), align, run.h), ("Right-aligned body copy wraps here.", 2, 42.0));
        let centred = [line("Centred two-line", 30.0, 0.0, 140.0), line("headline", 60.0, 22.0, 80.0)];
        assert_eq!(merge_lines(&[&centred[0], &centred[1]]).1, 1);
        let heading = line("Title", 0.0, 0.0, 60.0);
        let far = line("Next block", 0.0, 80.0, 90.0);
        assert!(!continues_paragraph(&heading, &far));
        let bold = TextRun { weight: 700.0, ..line("Bold", 0.0, 22.0, 40.0) };
        assert!(!continues_paragraph(&heading, &bold));

        // The scene's own paragraph facts win over the layout guess.
        let para = |id: u32, l: TextRun| TextRun { para: Some(id), align: Some("center".into()), lh: Some(28.0), box_: Some(beryl_core::scene::ParaBox { x: 0.0, w: 300.0 }), ..l };
        let (a, b, c) = (para(1, line("One", 0.0, 0.0, 100.0)), para(1, line("two", 0.0, 22.0, 60.0)), para(2, line("Next", 0.0, 44.0, 60.0)));
        assert!(continues_paragraph(&a, &b) && !continues_paragraph(&b, &c), "lines of one text node, not the next");
        let (run, align) = merge_lines(&[&a, &b]);
        assert_eq!((align, run.x, run.w, run.lh), (1, 0.0, 300.0, Some(28.0)));
    }

    #[test]
    fn fig_archive_always_carries_a_thumbnail_figma_requires() {
        let frames = vec![("Card".into(), sample_scene(1))];
        for thumb in [None, Some(b"not a png".to_vec())] {
            let zip_bytes = encode_fig_archive(&frames, thumb).unwrap();
            let mut zip = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes)).unwrap();
            let mut png = Vec::new();
            std::io::Read::read_to_end(&mut zip.by_name("thumbnail.png").unwrap(), &mut png).unwrap();
            let img = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap();
            let mut meta = String::new();
            std::io::Read::read_to_string(&mut zip.by_name("meta.json").unwrap(), &mut meta).unwrap();
            let meta: serde_json::Value = serde_json::from_str(&meta).unwrap();
            assert_eq!(meta["client_meta"]["thumbnail_size"]["width"], img.width());
            assert_eq!(meta["client_meta"]["thumbnail_size"]["height"], img.height());
        }
    }

    #[test]
    fn imports_1000_node_figma_frame_under_1500ms() {
        let frames = vec![("Dense Grid".into(), sample_scene(1000))];
        let clip_html = encode_figma_clipboard(&frames);
        let clip = parse_clipboard_html(&clip_html).unwrap();

        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Perf.beryl");
        let mut project = beryl_core::project::Project::create(&dir, "Perf").unwrap();
        let page_id = project.pages()[0].id.clone();

        let report = import_fig_bytes(
            &mut project,
            &dir,
            &page_id,
            &clip.bytes,
            "Figma clipboard",
            "figma-clipboard",
            "user:local",
        )
        .unwrap();

        assert_eq!(report.frame_ids.len(), 1);
        assert!(report.total_nodes() >= 1000, "total: {}", report.total_nodes());
        assert_eq!(report.failed, 0);
        assert!(
            report.elapsed_ms < 1500,
            "1000-node Figma paste took {}ms (budget < 1500ms)",
            report.elapsed_ms
        );
    }
}
