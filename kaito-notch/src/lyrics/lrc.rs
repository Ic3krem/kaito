//! LRC parser: `[mm:ss.xx]text`, several stamps per line, `[offset:±ms]`; metadata tags are ignored.

/// (time ms, line) sorted by time. A positive offset shows lines earlier (LRC convention).
pub fn parse_lrc(text: &str) -> Vec<(u64, String)> {
    let mut offset: i64 = 0;
    let mut out = Vec::new();
    for raw in text.lines() {
        let mut rest = raw.trim();
        let mut stamps = Vec::new();
        while let Some(body) = rest.strip_prefix('[') {
            let Some(end) = body.find(']') else { break };
            let tag = &body[..end];
            rest = &body[end + 1..];
            if let Some(o) = tag.strip_prefix("offset:") { offset = o.trim().parse().unwrap_or(0); continue; }
            match stamp(tag) { Some(ms) => stamps.push(ms), None => {} } // ar:, ti:, length: … are metadata
        }
        for ms in stamps { out.push((ms, rest.trim().to_string())); }
    }
    for l in &mut out { l.0 = (l.0 as i64 - offset).max(0) as u64; }
    out.sort_by_key(|l| l.0);
    out
}

/// "mm:ss.xx" / "mm:ss.xxx" / "mm:ss" → ms.
fn stamp(tag: &str) -> Option<u64> {
    let (m, s) = tag.split_once(':')?;
    let m: u64 = m.trim().parse().ok()?;
    let (sec, frac) = s.split_once('.').unwrap_or((s, ""));
    let sec: u64 = sec.trim().parse().ok()?;
    if !frac.chars().all(|c| c.is_ascii_digit()) || frac.len() > 3 { return None; }
    let frac_ms = if frac.is_empty() { 0 } else { frac.parse::<u64>().ok()? * 10u64.pow(3 - frac.len() as u32) };
    Some(m * 60_000 + sec * 1000 + frac_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_lrc_basic() {
        let l = parse_lrc("[00:01.50]Hello\n[00:03.250]World\n");
        assert_eq!(l, vec![(1500, "Hello".into()), (3250, "World".into())]);
    }

    #[test]
    fn parse_lrc_multi_stamps() {
        let l = parse_lrc("[00:10.00][00:02.00]Chorus\n[00:05.00]Verse");
        assert_eq!(l, vec![(2000, "Chorus".into()), (5000, "Verse".into()), (10000, "Chorus".into())]);
    }

    #[test]
    fn parse_lrc_offset_tag() {
        assert_eq!(parse_lrc("[offset:+500]\n[00:02.00]a"), vec![(1500, "a".into())]);
        assert_eq!(parse_lrc("[offset:-500]\n[00:02.00]a"), vec![(2500, "a".into())]);
    }

    #[test]
    fn parse_lrc_ignores_metadata() {
        let l = parse_lrc("[ar:Someone]\n[ti:Song]\n[length:03:20]\n[00:01.00]Line\nno stamp here");
        assert_eq!(l, vec![(1000, "Line".into())]);
    }
}
