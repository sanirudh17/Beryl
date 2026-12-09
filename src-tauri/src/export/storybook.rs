// SPDX-License-Identifier: AGPL-3.0-only
//! Storybook export (step 13, D-173): a frame as a CSF 3 stories file. The frame and each main
//! component inside it become React components (JSX with Tailwind v4 classes, as `get_code`
//! writes them), each with a story, grouped under `Beryl/<frame>`.

use std::sync::Arc;

use tauri::{AppHandle, Manager};

use crate::documents::Workspace;

pub fn stories(app: &AppHandle, project: &str, page: &str, frame_id: &str, name: &str) -> Result<String, String> {
    let ws = app.state::<Arc<Workspace>>();
    let fmt = beryl_core::codegen::Format::Tailwind;
    let (frame_code, parts) = ws.with(project, |p| {
        let pg = p.page(page)?;
        let mains: Vec<(String, String)> = pg
            .subtree(frame_id)
            .into_iter()
            .filter(|id| id != frame_id)
            .filter_map(|id| {
                let n = pg.node(&id)?;
                let comp = n.link.iter().find(|(k, _)| k == "component").map(|(_, v)| v.clone())?;
                Some((id, n.name.unwrap_or(comp)))
            })
            .collect();
        let frame_code = p.code(page, frame_id, fmt)?;
        let mut parts = Vec::new();
        for (id, n) in mains {
            parts.push((n, p.code(page, &id, fmt)?));
        }
        Ok((frame_code, parts))
    })?;
    Ok(compose(name, &frame_code, &parts))
}

fn pascal(s: &str) -> String {
    super::pascal(s)
}

/// Renames the `export function X(` in `code` to `name`, and returns the code.
fn named(code: &str, name: &str) -> String {
    let current = code.split("export function ").nth(1).and_then(|s| s.split('(').next()).unwrap_or("");
    if current.is_empty() { code.to_owned() } else { code.replacen(&format!("export function {current}("), &format!("export function {name}("), 1) }
}

fn compose(frame_name: &str, frame_code: &str, parts: &[(String, String)]) -> String {
    let top = pascal(frame_name);
    let mut used = vec![top.clone()];
    let mut out = String::from("// Stories made by Beryl. Components use Tailwind v4 classes; tokens stay var(--name).\nimport type { Meta, StoryObj } from '@storybook/react'\n\n");
    out.push_str(&named(frame_code, &top).replace("import React from 'react'\n", ""));
    out.push('\n');
    let mut stories = vec![(top.clone(), top.clone())];
    for (n, code) in parts {
        let mut c = pascal(n);
        let mut i = 2;
        while used.contains(&c) {
            c = format!("{}{i}", pascal(n));
            i += 1;
        }
        used.push(c.clone());
        out.push_str(&named(code, &c).replace("import React from 'react'\n", ""));
        out.push('\n');
        stories.push((c.clone(), c));
    }
    out.push_str(&format!(
        "const meta = {{\n  title: 'Beryl/{}',\n  component: {top},\n  parameters: {{ layout: 'fullscreen' }},\n}} satisfies Meta<typeof {top}>\n\nexport default meta\n\n",
        frame_name.replace('\'', "\\'")
    ));
    for (i, (story, comp)) in stories.iter().enumerate() {
        if i == 0 {
            out.push_str(&format!("export const {story}Story: StoryObj<typeof meta> = {{ name: '{}' }}\n", frame_name.replace('\'', "\\'")));
        } else {
            out.push_str(&format!("\nexport const {story}Story: StoryObj<typeof meta> = {{\n  name: '{story}',\n  render: () => <{comp} />,\n  parameters: {{ layout: 'centered' }},\n}}\n"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stories_name_each_component_once() {
        let frame = "export function Layer() {\n  return <main />\n}\n";
        let btn = "export function Layer() {\n  return <button className=\"px-4\">Buy</button>\n}\n";
        let s = compose("Home page", frame, &[("Button".into(), btn.into()), ("button".into(), btn.into())]);
        assert!(s.contains("export function HomePage("));
        assert!(s.contains("export function Button("));
        assert!(s.contains("export function Button2("));
        assert!(s.contains("title: 'Beryl/Home page'"));
        assert!(s.contains("render: () => <Button2 />"));
        assert_eq!(s.matches("export default meta").count(), 1);
    }
}
