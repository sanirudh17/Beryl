// SPDX-License-Identifier: AGPL-3.0-only
//! Images an agent makes for a frame (D-222). Beryl has no image model and holds no key (BUILD §1):
//! the agent makes the picture with its own image tool. `generate_image` first shows where it will
//! go (a placeholder with the prompt on the canvas), then takes the picture, files it in the
//! project's assets and puts it in the frame. Nothing leaves the machine.

use base64::Engine as _;

/// The largest image accepted from an agent.
pub const MAX_BYTES: usize = 24 << 20;

/// An aspect ratio, `width:height`, as width / height (between 1:5 and 5:1).
pub fn aspect_ratio(a: &str) -> Option<f64> {
    let (w, h) = a.split_once(':')?;
    let (w, h): (f64, f64) = (w.trim().parse().ok()?, h.trim().parse().ok()?);
    (w > 0.0 && h > 0.0 && (0.2..=5.0).contains(&(w / h))).then_some(w / h)
}

fn decode_base64(s: &str) -> Result<Vec<u8>, String> {
    let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = base64::engine::general_purpose::STANDARD.decode(clean).map_err(|_| "the image data is not base64".to_owned())?;
    if bytes.len() > MAX_BYTES {
        return Err(format!("the image is over {} MB", MAX_BYTES >> 20));
    }
    Ok(bytes)
}

/// An image an agent made: a data URL or bare base64 of a PNG, JPEG, WebP or GIF.
pub fn from_agent(image: &str) -> Result<Vec<u8>, String> {
    let body = match image.split_once(',') {
        Some((head, body)) if head.starts_with("data:image/") && head.ends_with(";base64") => body,
        Some(_) => return Err("image is a data:image/…;base64 URL or bare base64".into()),
        None => image,
    };
    decode_base64(body)
}

/// A short file name for a prompt: its first few words.
pub fn name_for(prompt: &str) -> String {
    let words: Vec<&str> = prompt.split_whitespace().take(5).collect();
    if words.is_empty() { "generated".into() } else { words.join(" ") }
}

/// A placeholder's job id from the agent: `img` and letters or digits, as `generate_image` made it.
pub fn job_ok(job: &str) -> bool {
    job.len() <= 48 && job.starts_with("img") && job.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agents_hand_over_data_urls_or_base64() {
        let png = base64::engine::general_purpose::STANDARD.encode(b"\x89PNG\r\n\x1a\nrest");
        assert!(from_agent(&format!("data:image/png;base64,{png}")).is_ok());
        assert!(from_agent(&png).is_ok());
        assert!(from_agent("data:text/html;base64,PGI+").is_err());
        assert!(from_agent("not base64!").is_err());
        assert_eq!(name_for("  A pocket drum machine on a desk, soft light "), "A pocket drum machine on");
    }

    #[test]
    fn ratios_and_jobs_are_checked() {
        assert_eq!(aspect_ratio("16:9"), Some(16.0 / 9.0));
        assert_eq!(aspect_ratio("1:9"), None, "too thin");
        assert_eq!(aspect_ratio("wide"), None);
        assert!(job_ok("imgAbC123"));
        assert!(!job_ok("img\"><script>"));
        assert!(!job_ok("abc"));
    }
}
