// SPDX-License-Identifier: AGPL-3.0-only
//! Linked repo scanning (D-167) over a small fixture repo, and (ignored) over any repo in
//! `BERYL_SCAN` for a by-eye check on real code.

use beryl_core::design::TokenKind;
use beryl_core::repo;
use std::fs;

#[test]
fn scans_a_fixture_repo() {
    let tmp = tempfile::tempdir().unwrap();
    let r = tmp.path();
    fs::write(r.join("package.json"), r#"{"name":"shop","scripts":{"dev":"vite --port 5199","build":"vite build"},"dependencies":{"react":"^19.0.0"},"devDependencies":{"tailwindcss":"^4.1.0"}}"#).unwrap();
    fs::write(r.join("pnpm-lock.yaml"), "").unwrap();
    fs::create_dir_all(r.join("src/components")).unwrap();
    fs::create_dir_all(r.join("node_modules/x")).unwrap();
    fs::write(r.join("node_modules/x/Bad.tsx"), "export function Bad() {}").unwrap();
    fs::write(r.join("src/index.css"), "@import 'tailwindcss';\n@theme {\n  --color-brand: #3355ff;\n  --radius-card: 14px;\n}\n.dark { --color-brand: #8899ff; }\n").unwrap();
    fs::write(r.join("src/components/Button.tsx"), "export function Button({ tone = 'brand', children }: { tone?: 'brand' | 'quiet'; children: React.ReactNode }) { return <button>{children}</button> }\n").unwrap();
    fs::write(r.join("src/components/Button.test.tsx"), "export function ButtonTest() {}").unwrap();
    fs::write(r.join("src/App.tsx"), "import { Button } from './components/Button'\nexport default function App() { return <Button tone=\"quiet\">Buy</Button> }\n").unwrap();

    let s = repo::scan(r).unwrap();
    assert_eq!(s.name.as_deref(), Some("shop"));
    assert_eq!(s.frameworks, vec!["react"]);
    assert_eq!(s.styling, vec!["tailwind-v4"]);
    assert_eq!(s.package_manager.as_deref(), Some("pnpm"));
    assert_eq!(s.dev_scripts, vec![("dev".to_owned(), "vite --port 5199".to_owned())]);
    let brand = s.tokens.iter().find(|t| t.name == "color-brand").unwrap();
    assert_eq!((brand.value.as_str(), brand.dark.as_deref(), brand.kind), ("#3355ff", Some("#8899ff"), TokenKind::Color));
    let names: Vec<_> = s.components.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, vec!["App", "Button"]);
    let tone = &s.components[1].props[0];
    assert_eq!((tone.name.as_str(), tone.ty.as_str(), tone.default.as_deref()), ("tone", "'brand' | 'quiet'", Some("'brand'")));
    assert_eq!(repo::usages(r, "Button", 3), vec!["src/App.tsx:2: export default function App() { return <Button tone=\"quiet\">Buy</Button> }"]);
    assert!(repo::inside(r, "../outside").is_err());
    assert!(repo::inside(r, "src/App.tsx").is_ok());
}

#[test]
#[ignore]
fn scan_env_repo() {
    let Ok(path) = std::env::var("BERYL_SCAN") else { return };
    let t = std::time::Instant::now();
    let s = repo::scan(std::path::Path::new(&path)).unwrap();
    println!("{} files in {:?}; frameworks {:?}; styling {:?}; scripts {:?}", s.files, t.elapsed(), s.frameworks, s.styling, s.dev_scripts);
    println!("{} tokens:", s.tokens.len());
    for tk in s.tokens.iter().take(25) {
        println!("  {} = {} / {:?} ({:?}) {}", tk.name, tk.value, tk.dark, tk.kind, tk.source);
    }
    println!("{} components:", s.components.len());
    for c in s.components.iter().take(40) {
        println!("  {} [{}] {} props: {}", c.name, c.export, c.path, c.props.iter().map(|p| format!("{}{}:{}", p.name, if p.optional { "?" } else { "" }, p.ty)).collect::<Vec<_>>().join(", "));
    }
}

#[test]
fn writable_paths_stay_in_the_repo() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("src")).unwrap();
    assert!(repo::writable(root, "src/components/Hero.tsx").is_ok(), "a new folder is fine");
    assert!(repo::writable(root, "/src/App.tsx").is_ok());
    for bad in ["../x.ts", "src/../../x.ts", ".git/config", "node_modules/a/index.js", "dist/app.js", "pnpm-lock.yaml", ".env.local", "C:/Windows/x", "src"] {
        assert!(repo::writable(root, bad).is_err(), "{bad} must be refused");
    }
}
