// SPDX-License-Identifier: AGPL-3.0-only
//! Shader layers outside the editor (D-197): the shared runtime (`src/design/shaderRuntime.js`)
//! for exported pages, and the compile check custom GLSL passes before a write accepts it.

use serde_json::Value;
use tauri::AppHandle;

const RUNTIME: &str = include_str!("../../src/design/shaderRuntime.js");

/// The runtime as a plain script: its `export`s become declarations.
pub fn runtime_script() -> String {
    RUNTIME.replace("\nexport function ", "\nfunction ").replace("\nexport const ", "\nconst ")
}

/// Every custom GLSL text in a tool's arguments (`material.glsl` anywhere, as `set_material`
/// carries it inside `apply_ops`).
pub fn glsl_in(args: &Value) -> Vec<String> {
    let mut out = Vec::new();
    fn walk(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(m) => {
                if let Some(Value::String(g)) = m.get("material").and_then(|x| x.get("glsl")) {
                    out.push(g.clone());
                }
                m.values().for_each(|x| walk(x, out));
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    walk(args, &mut out);
    out
}

/// Compiles custom GLSL in the hidden render window, as a layer would run it. A failure names
/// the line in the agent's own text. Without WebGL2 there nothing can be checked, so it passes.
pub async fn check(app: &AppHandle, glsl: &str) -> Result<(), String> {
    let expr = format!(
        "(() => {{ {}\n const gl = document.createElement('canvas').getContext('webgl2'); if (!gl) return {{ ok: true }}; return checkCustom(gl, {}); }})()",
        runtime_script(),
        serde_json::to_string(glsl).map_err(|e| e.to_string())?
    );
    let l = crate::render::load(app, "<!doctype html><html><body></body></html>", 16.0, 16.0, 1.0).await?;
    let v = l.eval(&expr).await?;
    if v["ok"].as_bool() == Some(true) {
        return Ok(());
    }
    let line = v["line"].as_u64().unwrap_or(0);
    let msg = v["message"].as_str().unwrap_or("the shader did not compile");
    Err(if line > 0 { format!("glsl line {line}: {msg}") } else { format!("glsl: {msg}") })
}

/// The exported page's player for its shader layers (`(selector, material)` pairs), or nothing.
pub fn player(layers: &[(String, Vec<(String, String)>)]) -> String {
    match data(layers) {
        Some(data) => format!("<script>\n{}\nboot({data})\n</script>\n", runtime_script()),
        None => String::new(),
    }
}

/// For a screenshot or picture: a script, run in the render page once the frame is in, that draws
/// each shader layer's still into the frame (its document is in an iframe). None without shaders.
pub fn stills(layers: &[(String, Vec<(String, String)>)]) -> Option<String> {
    let data = data(layers)?;
    Some(format!("(() => {{\n{}\nboot({data}, {{ doc: window.__doc(), still: true }}); window.__stills = false; const d = window.__doc(); Promise.all([...d.querySelectorAll('img[data-shader]')].map((i) => i.decode().catch(() => 0))).then(() => {{ window.__stills = true }}); return true\n}})()", runtime_script()))
}

/// The shader layers as the runtime's JSON list, or none when there are none.
fn data(layers: &[(String, Vec<(String, String)>)]) -> Option<String> {
    let list: Vec<Value> = layers
        .iter()
        .filter(|(_, m)| beryl_core::material::get(m, "kind") == Some("shader"))
        .map(|(sel, m)| {
            let get = |k: &str| beryl_core::material::get(m, k);
            let colors: Vec<&str> = get("colors").unwrap_or("#7c5cff, #00c2ff, #ff7ab6, #ffd166").split(',').map(str::trim).filter(|c| !c.is_empty()).collect();
            serde_json::json!({
                "sel": sel,
                "shader": get("shader").unwrap_or("mesh"),
                "colors": colors,
                "speed": get("speed").and_then(|s| s.parse::<f64>().ok()).unwrap_or(30.0),
                "seed": get("seed").and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0),
                "glsl": get("glsl"),
            })
        })
        .collect();
    if list.is_empty() {
        return None;
    }
    // `</` never appears inside the script: the JSON escapes it.
    Some(serde_json::to_string(&list).unwrap_or_default().replace("</", "<\\/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_glsl_in_apply_ops_and_builds_one_player() {
        let a = serde_json::json!({"ops": [{"op": "set_material", "ids": ["a"], "material": {"kind": "shader", "shader": "custom", "glsl": "void main(){ o = vec4(1.0); }"}}]});
        assert_eq!(glsl_in(&a), vec!["void main(){ o = vec4(1.0); }".to_owned()]);
        let m = |s: &str| vec![("kind".to_owned(), "shader".to_owned()), ("shader".to_owned(), s.to_owned())];
        let p = player(&[("[data-b-id=\"a\"]".into(), m("warp")), ("[data-b-id=\"b\"]".into(), m("custom")), ("x".into(), vec![("kind".into(), "glass".into())])]);
        assert_eq!(p.matches("<script>").count(), 1);
        assert!(p.contains("function boot(") && p.contains("\"shader\":\"warp\"") && !p.contains("
export "));
        assert!(!p.contains("\"sel\":\"x\""));
        assert!(player(&[("x".into(), vec![("kind".into(), "glass".into())])]).is_empty());
    }
}
