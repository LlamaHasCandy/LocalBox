use std::{path::{Path, PathBuf}, fs};

#[derive(Debug, Clone)]
pub struct LyricLine {
    pub at: Option<f32>,
    pub text: String,
}
pub fn load(path: &Path, override_file: Option<&PathBuf>) -> Vec<LyricLine> {
    let candidate = override_file.cloned().or_else(|| {
        let lrc = path.with_extension("lrc");
        if lrc.is_file() { Some(lrc) }
        else {
            let txt = path.with_extension("txt");
            if txt.is_file() { Some(txt) } else { None }
        }
    });
    let Some(path) = candidate else { return vec![]; };
    let Ok(content) = fs::read_to_string(path) else { return vec![]; };
    parse(&content)
}
pub fn parse(text: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    for raw in text.lines().take(25000) {
        let mut rest = raw.trim();
        let mut times = Vec::new();
        while let Some(after) = rest.strip_prefix('[') {
            let Some(end) = after.find(']') else { break; };
            let stamp = &after[..end];
            let at = stamp.split_once(':').and_then(|(m, s)| {
                let minutes = m.parse::<u32>().ok()?;
                let seconds = s.parse::<f32>().ok()?;
                Some(minutes as f32 * 60.0 + seconds)
            });
            // Ignore metadata like [ar:...] and [ti:...]
            if let Some(at) = at { times.push(at); }
            rest = after[end + 1..].trim();
        }
        if times.is_empty() && raw.trim_start().starts_with('[') { continue; }
        if times.is_empty() {
            if !rest.is_empty() { lines.push(LyricLine { at: None, text: rest.to_owned() }); }
        } else {
            for at in times { lines.push(LyricLine { at: Some(at), text: rest.to_owned() }); }
        }
    }
    if lines.iter().any(|l| l.at.is_some()) {
        lines.sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal));
    }
    lines
}
