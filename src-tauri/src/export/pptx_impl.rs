// SPDX-License-Identifier: AGPL-3.0-only
//! PowerPoint export (step 13, D-173): one slide per frame, built from the frame's scene as real
//! PowerPoint shapes (rectangles and rounded rectangles with fills, gradients, outlines and
//! shadows), editable text boxes, and pictures. Icons and anything PowerPoint cannot draw are
//! pictures cropped from the frame, and the report names them.
//!
//! The slide size is the first frame's; other frames are scaled to fit and centred.

use std::io::Write;

use base64::Engine;
use beryl_core::scene::{BoxNode, Fill, Node, Scene, SceneReport, TextRun, first_family, hex_alpha};
use tauri::AppHandle;

/// EMUs per CSS pixel (914400 per inch, 96 px per inch).
const EMU: f64 = 9525.0;

pub async fn pptx(app: &AppHandle, project: &str, page: &str, frames: &[(String, String)]) -> Result<(Vec<u8>, SceneReport), String> {
    let mut scenes = Vec::new();
    for (id, name) in frames {
        let sc = super::scene_for(app, project, page, id, true).await?;
        scenes.push((name.clone(), sc));
    }
    let mut report = SceneReport::default();
    for (_, sc) in &scenes {
        let r = sc.report();
        report.vector += r.vector;
        report.rasterized.extend(r.rasterized);
        report.truncated |= r.truncated;
    }
    Ok((write(&scenes)?, report))
}

struct Media {
    files: Vec<(String, Vec<u8>)>,
}

impl Media {
    /// Adds a picture from a data URL; returns its file name in ppt/media.
    fn add(&mut self, src: &str) -> Option<String> {
        let (head, b64) = src.strip_prefix("data:")?.split_once(',')?;
        let bytes = if head.ends_with(";base64") { base64::engine::general_purpose::STANDARD.decode(b64).ok()? } else { return None };
        let (ext, bytes) = if head.starts_with("image/png") {
            ("png", bytes)
        } else if head.starts_with("image/jpeg") {
            ("jpeg", bytes)
        } else {
            // WebP, AVIF, GIF, SVG…: PowerPoint opens PNG everywhere.
            let img = image::load_from_memory(&bytes).ok()?;
            let mut png = Vec::new();
            img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
            ("png", png)
        };
        let name = format!("image{}.{ext}", self.files.len() + 1);
        self.files.push((name.clone(), bytes));
        Some(name)
    }
}

struct Slide {
    xml: String,
    rels: Vec<(String, String)>,
    next: u32,
    /// Frame px → slide EMU.
    scale: f64,
    dx: f64,
    dy: f64,
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

impl Slide {
    fn id(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    fn xfrm(&self, x: f64, y: f64, w: f64, h: f64) -> String {
        let e = |v: f64| (v * self.scale * EMU).round().max(0.0) as i64;
        format!(
            "<a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>",
            ((x * self.scale + self.dx) * EMU).round() as i64,
            ((y * self.scale + self.dy) * EMU).round() as i64,
            e(w).max(1),
            e(h).max(1)
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn picture(&mut self, media: &mut Media, src: &str, name: &str, x: f64, y: f64, w: f64, h: f64, cover: bool) {
        let Some(file) = media.add(src) else { return };
        let rid = format!("rId{}", self.rels.len() + 2);
        self.rels.push((rid.clone(), format!("../media/{file}")));
        let id = self.id();
        let fill = if cover { "<a:srcRect/><a:stretch><a:fillRect/></a:stretch>" } else { "<a:stretch><a:fillRect/></a:stretch>" };
        self.xml.push_str(&format!(
            "<p:pic><p:nvPicPr><p:cNvPr id=\"{id}\" name=\"{}\"/><p:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"{rid}\"/>{fill}</p:blipFill><p:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>",
            esc(name),
            self.xfrm(x, y, w, h)
        ));
    }

    fn node(&mut self, media: &mut Media, n: &Node) {
        match n {
            Node::Text(t) => self.text(t),
            Node::Img(i) => {
                if let Some(src) = &i.src {
                    self.picture(media, src, i.name.as_deref().unwrap_or("Picture"), i.r.x, i.r.y, i.r.w, i.r.h, i.fit.as_deref() == Some("cover"));
                }
            }
            Node::Raster(r) => {
                if let Some(src) = &r.src {
                    self.picture(media, src, r.name.as_deref().unwrap_or("Picture"), r.r.x, r.r.y, r.r.w, r.r.h, false);
                }
            }
            // Scenes for PowerPoint carry icons as pictures (see `scene_for`).
            Node::Svg(_) => {}
            Node::Box(b) => self.boxed(media, b),
        }
    }

    fn solid(c: &str) -> Option<String> {
        let (hex, a) = hex_alpha(c)?;
        if a <= 0.0 {
            return None;
        }
        let alpha = if a < 1.0 { format!("<a:alpha val=\"{}\"/>", (a * 100_000.0).round() as i64) } else { String::new() };
        Some(format!("<a:solidFill><a:srgbClr val=\"{}\">{alpha}</a:srgbClr></a:solidFill>", hex[1..].to_uppercase()))
    }

    fn boxed(&mut self, media: &mut Media, b: &BoxNode) {
        let mut fill = b.bg.as_deref().and_then(Self::solid);
        let mut pictures = Vec::new();
        for f in &b.fills {
            match f {
                Fill::Linear { angle, stops } => {
                    let gs: String = stops
                        .iter()
                        .filter_map(|s| {
                            let (hex, a) = hex_alpha(&s.c)?;
                            let alpha = if a < 1.0 { format!("<a:alpha val=\"{}\"/>", (a * 100_000.0).round() as i64) } else { String::new() };
                            Some(format!("<a:gs pos=\"{}\"><a:srgbClr val=\"{}\">{alpha}</a:srgbClr></a:gs>", (s.p.clamp(0.0, 1.0) * 100_000.0).round() as i64, hex[1..].to_uppercase()))
                        })
                        .collect();
                    // CSS 0deg points up; DrawingML 0 points right, clockwise.
                    let ang = ((angle - 90.0).rem_euclid(360.0) * 60_000.0).round() as i64;
                    fill = Some(format!("<a:gradFill rotWithShape=\"1\"><a:gsLst>{gs}</a:gsLst><a:lin ang=\"{ang}\" scaled=\"0\"/></a:gradFill>"));
                }
                Fill::Radial { stops, .. } => {
                    let gs: String = stops
                        .iter()
                        .filter_map(|s| {
                            let (hex, _) = hex_alpha(&s.c)?;
                            Some(format!("<a:gs pos=\"{}\"><a:srgbClr val=\"{}\"/></a:gs>", (s.p.clamp(0.0, 1.0) * 100_000.0).round() as i64, hex[1..].to_uppercase()))
                        })
                        .collect();
                    fill = Some(format!("<a:gradFill rotWithShape=\"1\"><a:gsLst>{gs}</a:gsLst><a:path path=\"circle\"><a:fillToRect l=\"50000\" t=\"50000\" r=\"50000\" b=\"50000\"/></a:path></a:gradFill>"));
                }
                Fill::Image { src, size, .. } => pictures.push((src.clone(), size == "cover")),
            }
        }
        let line = b.border.as_ref().and_then(|bd| {
            let w = bd.w.iter().copied().fold(0.0, f64::max);
            if w <= 0.0 {
                return None;
            }
            let solid = Self::solid(&bd.c[bd.w.iter().position(|v| *v == w).unwrap_or(0)])?;
            let dash = match bd.style.as_deref() {
                Some("dashed") => "<a:prstDash val=\"dash\"/>",
                Some("dotted") => "<a:prstDash val=\"sysDot\"/>",
                _ => "",
            };
            Some(format!("<a:ln w=\"{}\">{solid}{dash}</a:ln>", (w * self.scale * EMU).round() as i64))
        });
        let shadow = b.shadow.iter().flatten().find(|s| !s.inset.unwrap_or(false)).and_then(|s| {
            let (hex, a) = hex_alpha(&s.c)?;
            let dist = s.x.hypot(s.y);
            let dir = (s.y.atan2(s.x).to_degrees().rem_euclid(360.0) * 60_000.0).round() as i64;
            Some(format!(
                "<a:effectLst><a:outerShdw blurRad=\"{}\" dist=\"{}\" dir=\"{dir}\" algn=\"ctr\" rotWithShape=\"0\"><a:srgbClr val=\"{}\"><a:alpha val=\"{}\"/></a:srgbClr></a:outerShdw></a:effectLst>",
                (s.blur * self.scale * EMU).round() as i64,
                (dist * self.scale * EMU).round() as i64,
                hex[1..].to_uppercase(),
                (a * 100_000.0).round() as i64
            ))
        });
        if fill.is_some() || line.is_some() || shadow.is_some() {
            let geom = match b.radius {
                Some(k) if k[0] > 0.0 => {
                    let adj = (k[0] / b.r.w.min(b.r.h).max(1.0) * 100_000.0).round().min(50_000.0) as i64;
                    format!("<a:prstGeom prst=\"roundRect\"><a:avLst><a:gd name=\"adj\" fmla=\"val {adj}\"/></a:avLst></a:prstGeom>")
                }
                _ => "<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>".into(),
            };
            let id = self.id();
            let alpha = b.opacity.map(|o| o.clamp(0.0, 1.0)).unwrap_or(1.0);
            let mut fill = fill.unwrap_or_else(|| "<a:noFill/>".into());
            // A see-through layer: its alpha on the solid colour.
            if alpha < 1.0 && fill.starts_with("<a:solidFill>") && !fill.contains("<a:alpha") {
                fill = fill.replace("</a:srgbClr>", &format!("<a:alpha val=\"{}\"/></a:srgbClr>", (alpha * 100_000.0).round() as i64));
            }
            self.xml.push_str(&format!(
                "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{}\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>{}{geom}{fill}{}{}</p:spPr></p:sp>",
                esc(b.name.as_deref().unwrap_or(&b.tag)),
                self.xfrm(b.r.x, b.r.y, b.r.w, b.r.h),
                line.unwrap_or_else(|| "<a:ln><a:noFill/></a:ln>".into()),
                shadow.unwrap_or_default()
            ));
        }
        for (src, cover) in pictures {
            self.picture(media, &src, b.name.as_deref().unwrap_or("Background"), b.r.x, b.r.y, b.r.w, b.r.h, cover);
        }
        for k in &b.kids {
            self.node(media, k);
        }
    }

    fn text(&mut self, t: &TextRun) {
        let Some((hex, a)) = hex_alpha(&t.color) else { return };
        if a <= 0.0 || t.text.trim().is_empty() {
            return;
        }
        let id = self.id();
        // Points: CSS px × 0.75, in hundredths; PowerPoint's own size × the slide scale.
        let sz = (t.size * 0.75 * self.scale * 100.0).round().max(100.0) as i64;
        let alpha = if a < 1.0 { format!("<a:alpha val=\"{}\"/>", (a * 100_000.0).round() as i64) } else { String::new() };
        let spc = t.ls.map(|l| format!(" spc=\"{}\"", (l * 0.75 * self.scale * 100.0).round() as i64)).unwrap_or_default();
        let deco = match t.deco.as_deref() {
            Some(d) if d.contains("underline") => " u=\"sng\"",
            Some(d) if d.contains("line-through") => " strike=\"sngStrike\"",
            _ => "",
        };
        let fam = esc(&first_family(&t.family));
        // A little room so PowerPoint's own metrics never wrap the line.
        let w = t.w * 1.06 + t.size * 0.3;
        self.xml.push_str(&format!(
            "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"Text\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr><p:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap=\"none\" lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\" anchor=\"t\"><a:noAutofit/></a:bodyPr><a:lstStyle/><a:p><a:pPr><a:lnSpc><a:spcPct val=\"100000\"/></a:lnSpc></a:pPr><a:r><a:rPr lang=\"en-US\" sz=\"{sz}\"{}{}{spc}{deco} dirty=\"0\"><a:solidFill><a:srgbClr val=\"{}\">{alpha}</a:srgbClr></a:solidFill><a:latin typeface=\"{fam}\"/><a:cs typeface=\"{fam}\"/></a:rPr><a:t>{}</a:t></a:r></a:p></p:txBody></p:sp>",
            self.xfrm(t.x, t.y, w, t.h),
            if t.weight >= 600.0 { " b=\"1\"" } else { "" },
            if t.italic { " i=\"1\"" } else { "" },
            hex[1..].to_uppercase(),
            esc(&t.text)
        ));
    }
}

/// The deck for `scenes` (name, scene), as PPTX bytes.
pub fn write(scenes: &[(String, Scene)]) -> Result<Vec<u8>, String> {
    let (sw, sh) = scenes.first().map(|(_, s)| (s.w.max(1.0), s.h.max(1.0))).ok_or("nothing to export")?;
    let mut media = Media { files: Vec::new() };
    let mut slides = Vec::new();
    for (name, sc) in scenes {
        let scale = (sw / sc.w.max(1.0)).min(sh / sc.h.max(1.0));
        let mut s = Slide { xml: String::new(), rels: Vec::new(), next: 1, scale, dx: (sw - sc.w * scale) / 2.0, dy: (sh - sc.h * scale) / 2.0 };
        if let Some(root) = &sc.scene {
            s.node(&mut media, root);
        }
        slides.push((name.clone(), s));
    }
    let cx = (sw * EMU).round() as i64;
    let cy = (sh * EMU).round() as i64;

    let buf = std::io::Cursor::new(Vec::new());
    let mut z = zip::ZipWriter::new(buf);
    let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let put = |z: &mut zip::ZipWriter<std::io::Cursor<Vec<u8>>>, path: &str, data: &[u8]| -> Result<(), String> {
        z.start_file(path, opt).map_err(|e| e.to_string())?;
        z.write_all(data).map_err(|e| e.to_string())
    };
    const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
    const NS: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";
    const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

    let slide_types: String = (1..=slides.len()).map(|i| format!("<Override PartName=\"/ppt/slides/slide{i}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>")).collect();
    put(&mut z, "[Content_Types].xml", format!("{X}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/><Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/><Override PartName=\"/ppt/slideMasters/slideMaster1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml\"/><Override PartName=\"/ppt/slideLayouts/slideLayout1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml\"/><Override PartName=\"/ppt/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/><Override PartName=\"/ppt/presProps.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presProps+xml\"/><Override PartName=\"/ppt/viewProps.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.viewProps+xml\"/><Override PartName=\"/ppt/tableStyles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.tableStyles+xml\"/><Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/><Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/>{slide_types}</Types>").as_bytes())?;
    put(&mut z, "_rels/.rels", format!("{X}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"ppt/presentation.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/><Relationship Id=\"rId3\" Type=\"{REL}/extended-properties\" Target=\"docProps/app.xml\"/></Relationships>").as_bytes())?;
    put(&mut z, "docProps/core.xml", format!("{X}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><dc:title>{}</dc:title><dc:creator>Beryl</dc:creator></cp:coreProperties>", esc(&slides[0].0)).as_bytes())?;
    put(&mut z, "docProps/app.xml", format!("{X}<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>Beryl</Application><Slides>{}</Slides></Properties>", slides.len()).as_bytes())?;

    let sld_ids: String = (1..=slides.len()).map(|i| format!("<p:sldId id=\"{}\" r:id=\"rId{}\"/>", 255 + i, i + 1)).collect();
    put(&mut z, "ppt/presentation.xml", format!("{X}<p:presentation {NS} saveSubsetFonts=\"1\"><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst><p:sldIdLst>{sld_ids}</p:sldIdLst><p:sldSz cx=\"{cx}\" cy=\"{cy}\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/><p:defaultTextStyle><a:lvl1pPr><a:defRPr lang=\"en-US\"/></a:lvl1pPr></p:defaultTextStyle></p:presentation>").as_bytes())?;
    let n = slides.len();
    let pres_rels: String = (1..=n).map(|i| format!("<Relationship Id=\"rId{}\" Type=\"{REL}/slide\" Target=\"slides/slide{i}.xml\"/>", i + 1)).collect();
    put(&mut z, "ppt/_rels/presentation.xml.rels", format!("{X}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/slideMaster\" Target=\"slideMasters/slideMaster1.xml\"/>{pres_rels}<Relationship Id=\"rId{}\" Type=\"{REL}/theme\" Target=\"theme/theme1.xml\"/><Relationship Id=\"rId{}\" Type=\"{REL}/presProps\" Target=\"presProps.xml\"/><Relationship Id=\"rId{}\" Type=\"{REL}/viewProps\" Target=\"viewProps.xml\"/><Relationship Id=\"rId{}\" Type=\"{REL}/tableStyles\" Target=\"tableStyles.xml\"/></Relationships>", n + 2, n + 3, n + 4, n + 5).as_bytes())?;
    put(&mut z, "ppt/presProps.xml", format!("{X}<p:presentationPr {NS}/>").as_bytes())?;
    put(&mut z, "ppt/viewProps.xml", format!("{X}<p:viewPr {NS}><p:normalViewPr><p:restoredLeft sz=\"15620\"/><p:restoredTop sz=\"94660\"/></p:normalViewPr><p:gridSpacing cx=\"76200\" cy=\"76200\"/></p:viewPr>").as_bytes())?;
    put(&mut z, "ppt/tableStyles.xml", format!("{X}<a:tblStyleLst xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" def=\"{{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}}\"/>").as_bytes())?;
    let empty_tree = "<p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld>";
    put(&mut z, "ppt/slideMasters/slideMaster1.xml", format!("{X}<p:sldMaster {NS}>{empty_tree}<p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/><p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle><a:lvl1pPr><a:defRPr/></a:lvl1pPr></p:titleStyle><p:bodyStyle><a:lvl1pPr><a:defRPr/></a:lvl1pPr></p:bodyStyle><p:otherStyle><a:lvl1pPr><a:defRPr/></a:lvl1pPr></p:otherStyle></p:txStyles></p:sldMaster>").as_bytes())?;
    put(&mut z, "ppt/slideMasters/_rels/slideMaster1.xml.rels", format!("{X}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/><Relationship Id=\"rId2\" Type=\"{REL}/theme\" Target=\"../theme/theme1.xml\"/></Relationships>").as_bytes())?;
    put(&mut z, "ppt/slideLayouts/slideLayout1.xml", format!("{X}<p:sldLayout {NS} type=\"blank\" preserve=\"1\"><p:cSld name=\"Blank\"><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>").as_bytes())?;
    put(&mut z, "ppt/slideLayouts/_rels/slideLayout1.xml.rels", format!("{X}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/slideMaster\" Target=\"../slideMasters/slideMaster1.xml\"/></Relationships>").as_bytes())?;
    put(&mut z, "ppt/theme/theme1.xml", format!("{X}{THEME}").as_bytes())?;
    for (i, (_, s)) in slides.iter().enumerate() {
        let i = i + 1;
        put(&mut z, &format!("ppt/slides/slide{i}.xml"), format!("{X}<p:sld {NS}><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>", s.xml).as_bytes())?;
        let rels: String = s.rels.iter().map(|(id, t)| format!("<Relationship Id=\"{id}\" Type=\"{REL}/image\" Target=\"{t}\"/>")).collect();
        put(&mut z, &format!("ppt/slides/_rels/slide{i}.xml.rels"), format!("{X}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/>{rels}</Relationships>").as_bytes())?;
    }
    for (name, bytes) in &media.files {
        put(&mut z, &format!("ppt/media/{name}"), bytes)?;
    }
    Ok(z.finish().map_err(|e| e.to_string())?.into_inner())
}

const THEME: &str = r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Beryl"><a:themeElements><a:clrScheme name="Beryl"><a:dk1><a:srgbClr val="111315"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="5B6168"/></a:dk2><a:lt2><a:srgbClr val="F0F1F3"/></a:lt2><a:accent1><a:srgbClr val="2068CB"/></a:accent1><a:accent2><a:srgbClr val="007B8F"/></a:accent2><a:accent3><a:srgbClr val="6356BF"/></a:accent3><a:accent4><a:srgbClr val="007C59"/></a:accent4><a:accent5><a:srgbClr val="9A6700"/></a:accent5><a:accent6><a:srgbClr val="C93838"/></a:accent6><a:hlink><a:srgbClr val="2068CB"/></a:hlink><a:folHlink><a:srgbClr val="6356BF"/></a:folHlink></a:clrScheme><a:fontScheme name="Beryl"><a:majorFont><a:latin typeface="Segoe UI"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont><a:minorFont><a:latin typeface="Segoe UI"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme><a:fmtScheme name="Beryl"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w="6350"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="12700"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="19050"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deck_with_shapes_text_and_pictures() {
        let json = r##"{"w":400,"h":300,"scene":{"t":"box","x":0,"y":0,"w":400,"h":300,"bg":"rgb(255, 255, 255)","kids":[
          {"t":"box","x":20,"y":20,"w":200,"h":100,"bg":"rgba(32, 104, 203, 0.5)","radius":[12,12,12,12],"name":"Card",
           "shadow":[{"x":0,"y":4,"blur":12,"spread":0,"c":"rgba(0,0,0,0.1)"}],"kids":[
            {"t":"text","text":"Pricing & plans","x":30,"y":30,"w":120,"h":20,"base":45,"family":"\"Inter\", sans-serif","size":16,"weight":700,"color":"rgb(17, 19, 21)"}]},
          {"t":"raster","x":250,"y":20,"w":4,"h":4,"why":"vector icon","src":"data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="}]}}"##;
        let sc: Scene = serde_json::from_str(json).unwrap();
        let bytes = write(&[("Home".into(), sc.clone()), ("Two".into(), sc)]).unwrap();
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut read = |p: &str| {
            let mut s = String::new();
            std::io::Read::read_to_string(&mut z.by_name(p).unwrap(), &mut s).unwrap();
            s
        };
        let slide = read("ppt/slides/slide1.xml");
        assert!(slide.contains("prst=\"roundRect\""));
        assert!(slide.contains("<a:t>Pricing &amp; plans</a:t>"));
        assert!(slide.contains("sz=\"1200\" b=\"1\""));
        assert!(slide.contains("typeface=\"Inter\""));
        assert!(slide.contains("<a:alpha val=\"50000\"/>"));
        assert!(slide.contains("<p:pic>"));
        assert!(read("ppt/presentation.xml").contains("cx=\"3810000\" cy=\"2857500\""));
        assert!(read("ppt/slides/_rels/slide2.xml.rels").contains("../media/image2.png"));
        assert!(read("[Content_Types].xml").contains("/ppt/slides/slide2.xml"));
    }
}
