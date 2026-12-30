//! The chat inside the notch: the tail of the last-used chat, kept in step with kaito-agents' events, and how it is
//! drawn. The whole chat (markdown, step output, brains) lives in the chat window; this keeps to plain text.
use super::kit::{self, circle, font, rgba, rrect, text, white, width, W};
use crate::notch::RectF;
use serde_json::{json, Value};
use skia_safe::{Canvas, Font};
use std::cell::{Cell, RefCell};

const LINE: f32 = 17.0;
const GAP: f32 = 7.0;
/// Longest message shown; the chat window has the rest (agents/rpc.mjs trims history to the same length).
const SHORT: usize = 4000;
const KEEP: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who { You, Kaito, Step, Error, Note }

#[derive(Debug)]
pub struct Msg {
    pub who: Who,
    pub text: String,
    step: String,
    /// Wrapped lines for one width; cleared when the text changes.
    lines: RefCell<Option<(f32, Vec<String>)>>,
}

impl Msg {
    fn new(who: Who, text: impl Into<String>) -> Self { Msg { who, text: text.into(), step: String::new(), lines: RefCell::new(None) } }
    fn set(&mut self, text: String) { self.text = text; *self.lines.borrow_mut() = None; }
}

#[derive(Default)]
pub struct Thread {
    pub chat: Option<String>,
    pub project: String,
    pub msgs: Vec<Msg>,
    /// A run is going on in this chat (from here or from the chat window).
    pub running: bool,
    run: Option<String>,
    /// The run you stopped: its last events change nothing.
    dead: Option<String>,
    /// The streamed answer as it came (markdown); the last message shows it while Some.
    raw: Option<String>,
    /// "New" was pressed: the next message starts a chat.
    pub fresh: bool,
    /// Distance from the newest line, and the text height it was measured against.
    scroll: Cell<f32>,
    height: Cell<f32>,
}

impl Thread {
    fn push(&mut self, m: Msg) {
        // steps go above the answer being written, so the answer stays last
        let at = if self.raw.is_some() { self.msgs.len() - 1 } else { self.msgs.len() };
        self.msgs.insert(at, m);
        if self.msgs.len() > KEEP { self.msgs.remove(0); }
    }

    /// Your message: shown at once, and the request that sends it.
    pub fn send(&mut self, t: String) -> (String, Value) {
        self.push(Msg::new(Who::You, t.clone()));
        self.running = true;
        self.run = None;
        self.scroll.set(0.0);
        let mut d = json!({ "text": t, "fresh": self.fresh });
        if let Some(c) = &self.chat { d["chatId"] = json!(c); }
        ("chat.ask".into(), d)
    }

    /// Stop: the thread stops now, whatever the run still sends.
    pub fn stop(&mut self) -> Option<(String, Value)> {
        let (chat, run) = (self.chat.clone()?, self.run.take()?);
        self.dead = Some(run);
        self.end();
        self.push(Msg::new(Who::Note, "Stopped"));
        Some(("chat.cancel".into(), json!({ "chatId": chat })))
    }

    /// An empty thread. A run going on in the old chat goes on; it just shows no more here.
    pub fn start_new(&mut self) {
        self.end();
        self.msgs.clear();
        self.fresh = true;
        self.scroll.set(0.0);
    }

    fn end(&mut self) { self.running = false; self.run = None; self.raw = None; }

    /// kaito-core or kaito-agents went away with a run going on: nothing more will come from it.
    pub fn lost(&mut self) {
        if !self.running { return; }
        self.dead = self.run.take();
        self.end();
        self.push(Msg::new(Who::Error, "Kaito's agents stopped before they finished."));
    }

    /// kaito-agents came (back) up: what it runs is asked again with chat.latest.
    pub fn restarted(&mut self) { self.lost(); self.dead = None; }

    /// The reply to one of our requests. Some(text) = it was not sent: put it back in the box.
    pub fn reply(&mut self, kind: &str, ok: bool, body: &Value) -> Option<String> {
        match (kind, ok) {
            ("chat.ask", true) => {
                self.chat = body["chatId"].as_str().map(Into::into);
                self.project = body["project"].as_str().unwrap_or_default().into();
                self.fresh = false;
                if self.running && self.run.is_none() { self.run = body["runId"].as_str().map(Into::into); }
            }
            ("chat.ask", false) => {
                self.end();
                let back = self.msgs.pop_if(|m| m.who == Who::You).map(|m| m.text);
                self.push(Msg::new(Who::Error, why(body.as_str().unwrap_or("error"), "")));
                return back;
            }
            ("chat.latest", true) if !self.running && !self.fresh => self.load(body),
            _ => {}
        }
        None
    }

    fn load(&mut self, b: &Value) {
        self.chat = b["chatId"].as_str().map(Into::into);
        self.project = b["project"].as_str().unwrap_or_default().into();
        self.msgs.clear();
        self.scroll.set(0.0);
        for e in b["events"].as_array().into_iter().flatten() {
            let t = e["text"].as_str().unwrap_or_default();
            match e["kind"].as_str().unwrap_or_default() {
                "user" => self.push(Msg::new(Who::You, clip(t))),
                "assistant" => self.push(Msg::new(Who::Kaito, clip(&flat(t)))),
                "step" => self.step(e),
                "error" => self.push(error(e)),
                _ => {}
            }
        }
        self.run = b["runId"].as_str().map(Into::into);
        self.running = self.run.is_some();
    }

    /// chat.user / chat.delta / chat.step / chat.assistant / chat.error / chat.done.
    /// True: another chat was used elsewhere, so ask for the latest one.
    pub fn event(&mut self, name: &str, d: &Value) -> bool {
        let (chat, run) = (d["chatId"].as_str(), d["runId"].as_str());
        if run.is_some() && run == self.dead.as_deref() { return false; }
        if name == "chat.user" {
            let t = d["text"].as_str().unwrap_or_default();
            if self.running && self.run.is_none() && self.msgs.last().is_some_and(|m| m.who == Who::You && m.text == t) {
                self.chat = chat.map(Into::into); // ours, seen before its reply
                self.run = run.map(Into::into);
                self.fresh = false;
                return false;
            }
            if self.fresh || chat != self.chat.as_deref() { return !self.running && !self.fresh; }
            self.push(Msg::new(Who::You, clip(t)));
        }
        if self.fresh || chat.is_none() || chat != self.chat.as_deref() { return false; }
        if self.run.is_some() && run != self.run.as_deref() { return false; } // another run of this chat, still queued
        if name != "chat.done" { self.running = true; self.run = run.map(Into::into); }
        match name {
            "chat.delta" => {
                let first = self.raw.is_none();
                let raw = self.raw.get_or_insert_default();
                raw.push_str(d["text"].as_str().unwrap_or_default());
                if first { self.msgs.push(Msg::new(Who::Kaito, "")); }
                let m = self.msgs.last_mut().unwrap();
                if !m.text.ends_with(MORE) { m.set(clip(&flat(raw))); }
            }
            "chat.step" if d["delta"].is_null() => self.step(d),
            "chat.assistant" => {
                let t = clip(&flat(d["text"].as_str().unwrap_or_default()));
                if self.raw.take().is_none() { self.push(Msg::new(Who::Kaito, t)); }
                else if !t.is_empty() { self.msgs.last_mut().unwrap().set(t); }
            }
            "chat.error" => { self.raw = None; self.push(error(d)); }
            "chat.done" => self.end(),
            _ => {}
        }
        false
    }

    fn step(&mut self, d: &Value) {
        let id = d["stepId"].as_str().unwrap_or_default();
        let agent = d["agent"].as_str().unwrap_or("Agent");
        let one = |k: &str| d[k].as_str().and_then(|t| t.lines().find(|l| !l.trim().is_empty())).map(|l| l.trim().chars().take(90).collect::<String>());
        let t = match d["status"].as_str().unwrap_or_default() {
            "running" => match (one("tool"), one("task")) { (Some(t), _) => format!("▸ {agent}: using {t}"), (_, Some(t)) => format!("▸ {agent}: {t}"), _ => format!("▸ {agent}") },
            "done" => match d["files"].as_array().map_or(0, Vec::len) { 0 => format!("✓ {agent} finished"), n => format!("✓ {agent} finished · {n} changed file{}", if n > 1 { "s" } else { "" }) },
            "cancelled" => format!("✕ {agent} stopped"),
            _ => format!("✕ {agent} could not finish"),
        };
        match self.msgs.iter_mut().rev().find(|m| m.who == Who::Step && m.step == id) {
            Some(m) => m.set(t),
            None => { let mut m = Msg::new(Who::Step, t); m.step = id.into(); self.push(m); }
        }
    }

    /// The first line of the last answer, for the pill.
    pub fn headline(&self) -> Option<String> {
        let m = self.msgs.iter().rev().find(|m| m.who == Who::Kaito)?;
        Some(m.text.lines().find(|l| !l.trim().is_empty())?.trim().chars().take(70).collect())
    }

    // ---------------------------------------------------------------- view

    /// Positive = towards older messages. The paint keeps it inside the text.
    pub fn scroll_by(&self, d: f32) { self.scroll.set((self.scroll.get() + d).max(0.0)); }
    pub fn scrolled(&self) -> f32 { self.scroll.get() }

    fn waiting(&self) -> bool { self.running && self.raw.is_none() }

    /// Height of the whole text at this width (wraps what changed).
    pub fn text_h(&self, width: f32) -> f32 {
        let (f, sf) = (font(W::Regular, 12.5), font(W::Regular, 11.5));
        let mut total = 0.0;
        for m in &self.msgs {
            let w = if m.who == Who::You { bubble(width) - 20.0 } else { width - 8.0 };
            let mut c = m.lines.borrow_mut();
            if !matches!(&*c, Some((cw, _)) if *cw == w) { *c = Some((w, if m.who == Who::Step { vec![kit::fit(&m.text, &sf, w)] } else { wrap(&m.text, &f, w) })); }
            total += c.as_ref().unwrap().1.len() as f32 * LINE + if m.who == Who::You { 8.0 } else { 0.0 } + GAP;
        }
        total + if self.waiting() { LINE + GAP } else { 0.0 }
    }

    pub fn paint(&self, cv: &Canvas, r: RectF, now: u64) {
        let (f, sf) = (font(W::Regular, 12.5), font(W::Regular, 11.5));
        let total = self.text_h(r.w);
        // reading older text while new text arrives: stay where you are
        let grew = total - self.height.replace(total);
        if self.scroll.get() > 0.0 && grew > 0.0 { self.scroll.set(self.scroll.get() + grew); }
        let over = (total - r.h).max(0.0);
        self.scroll.set(self.scroll.get().min(over));
        let mut y = r.y - over + self.scroll.get();
        cv.save();
        cv.clip_rect(kit::rect(r), None, true);
        for m in &self.msgs {
            let c = m.lines.borrow();
            let lines = &c.as_ref().unwrap().1;
            let pad = if m.who == Who::You { 4.0 } else { 0.0 };
            let h = lines.len() as f32 * LINE + 2.0 * pad;
            if y + h > r.y && y < r.y + r.h {
                let mut x = r.x;
                if m.who == Who::You {
                    let w = lines.iter().map(|l| width(l, &f)).fold(0.0, f32::max).min(bubble(r.w) - 20.0) + 20.0;
                    x = r.x + r.w - 8.0 - w;
                    rrect(cv, RectF { x, y, w, h }, 11.0, white(0.14));
                    x += 10.0;
                }
                let (lf, col) = match m.who {
                    Who::You | Who::Kaito => (&f, white(0.95)),
                    Who::Step | Who::Note => (&sf, white(0.55)),
                    Who::Error => (&f, rgba(0xffb020, 1.0)),
                };
                for (i, l) in lines.iter().enumerate() {
                    let cy = y + pad + i as f32 * LINE + LINE / 2.0;
                    if cy > r.y - LINE && cy < r.y + r.h + LINE { text(cv, l, x, cy, lf, col, f32::MAX); }
                }
            }
            y += h + GAP;
        }
        if self.waiting() { text(cv, ["Thinking.", "Thinking..", "Thinking..."][(now / 1000 % 3) as usize], r.x, y + LINE / 2.0, &sf, white(0.55), r.w); }
        cv.restore();
        if over > 0.0 {
            let h = (r.h * r.h / total).max(18.0);
            rrect(cv, RectF { x: r.x + r.w - 3.0, y: r.y + (r.h - h) * (1.0 - self.scroll.get() / over), w: 3.0, h }, 1.5, white(0.25));
        }
        if self.scroll.get() > LINE { // newer text below
            circle(cv, r.x + r.w / 2.0, r.y + r.h - 11.0, 9.0, rgba(0x3a3a3a, 1.0));
            kit::text_center(cv, "↓", RectF { x: r.x + r.w / 2.0 - 9.0, y: r.y + r.h - 20.0, w: 18.0, h: 18.0 }, &font(W::Semibold, 11.0), white(1.0));
        }
    }
}

/// Widest bubble for your messages.
fn bubble(width: f32) -> f32 { (width * 0.8).floor() }

fn error(d: &Value) -> Msg {
    match d["error"].as_str().unwrap_or("error") {
        "cancelled" => Msg::new(Who::Note, "Stopped"),
        code => Msg::new(Who::Error, why(code, d["text"].as_str().unwrap_or_default())),
    }
}

/// What went wrong and what to do about it; the same words as chat/errors.mjs.
const ERRORS: [(&str, &str); 12] = [
    ("needs_key", "This model needs an API key: add it in the menu, AI connections."),
    ("needs_signin", "Sign in to this AI tool on this computer first, then try again."),
    ("not_installed", "The AI tool for this chat is not installed on this computer."),
    ("node_missing", "Kaito's AI needs Node.js 20 or newer. Install it from nodejs.org, then switch AI off and on in the menu."),
    ("unreachable", "Can't reach the model. Check your connection and try again."),
    ("folder_missing", "This project's folder is missing. Fix it in the menu, Agents."),
    ("claude_error", "Claude stopped with an error."),
    ("codex_error", "Codex stopped with an error."),
    ("stream_error", "The model's answer broke off. Try again."),
    ("http_401", "The model refused the API key. Check it in the menu, AI connections."),
    ("http_403", "The model refused the API key. Check it in the menu, AI connections."),
    ("http_429", "The model is over its limit. Wait a little, then try again."),
];

fn why(code: &str, detail: &str) -> String {
    let detail: String = detail.trim().chars().take(300).collect();
    match (code, ERRORS.iter().find(|(c, _)| *c == code)) {
        ("ai_off", _) => "Kaito's agents are not ready yet. Try again in a moment.".into(),
        // these say too little alone
        ("claude_error" | "codex_error", Some((_, t))) if !detail.is_empty() => format!("{t} {detail}"),
        (_, Some((_, t))) => t.to_string(),
        _ if detail.is_empty() => "Something went wrong. Try again.".into(),
        _ => detail,
    }
}

const MORE: &str = "… more in the full chat";

fn clip(t: &str) -> String {
    match t.char_indices().nth(SHORT) { Some((i, _)) => format!("{}{MORE}", &t[..i]), None => t.to_string() }
}

/// Markdown as plain text: no fences, heading, quote or bold marks, backticks or dividers; bullets as •; table rows as a · b; links as their text.
pub fn flat(md: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut code = false;
    for l in md.trim().lines() {
        let t = l.trim_start();
        if t.starts_with("```") { code = !code; continue; }
        if code { out.push(l.replace('\t', "  ")); continue; }
        // a divider, or the line under a table's head
        if t.contains("--") && t.chars().all(|c| "|:- ".contains(c)) { continue; }
        let indent = " ".repeat((l.len() - t.len()).min(8));
        let hashes = t.bytes().take_while(|b| *b == b'#').count();
        let body = if (1..=6).contains(&hashes) && t[hashes..].starts_with(' ') { t[hashes..].trim_start().to_string() }
            else if let Some(b) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) { format!("• {b}") }
            else if t.starts_with('|') { t.trim().trim_matches('|').split('|').map(str::trim).collect::<Vec<_>>().join(" · ") }
            else { t.strip_prefix("> ").unwrap_or(t).to_string() };
        let line = indent + &links(&body.replace("**", "").replace('`', ""));
        if line.trim().is_empty() && out.last().is_none_or(|p| p.trim().is_empty()) { continue; }
        out.push(line);
    }
    out.join("\n")
}

/// `[text](https://…)` → `text`.
fn links(s: &str) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some(a) = rest.find('[') {
        let link = rest[a..].find("](http").and_then(|m| Some((a + m, a + m + rest[a + m..].find(')')?)));
        let Some((mid, end)) = link else { break };
        out.push_str(&rest[..a]);
        out.push_str(&rest[a + 1..mid]);
        rest = &rest[end + 1..];
    }
    out + rest
}

/// Break text into lines no wider than `max`: at spaces, or inside a word that is wider than a line.
pub fn wrap(s: &str, f: &Font, max: f32) -> Vec<String> {
    let mut out = Vec::new();
    for para in s.split('\n') {
        let (mut line, mut used) = (String::new(), 0.0);
        for word in para.split_inclusive(' ') {
            let w = width(word, f);
            if used > 0.0 && used + width(word.trim_end(), f) > max { out.push(std::mem::take(&mut line)); used = 0.0; }
            if w <= max { line.push_str(word); used += w; continue; }
            for ch in word.chars() {
                let cw = width(ch.encode_utf8(&mut [0; 4]), f);
                if used > 0.0 && used + cw > max { out.push(std::mem::take(&mut line)); used = 0.0; }
                line.push(ch);
                used += cw;
            }
        }
        out.push(line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(t: &Thread) -> Vec<(Who, &str)> { t.msgs.iter().map(|m| (m.who, m.text.as_str())).collect() }
    fn ev(t: &mut Thread, name: &str, run: &str, extra: Value) -> bool {
        let mut d = json!({ "chatId": "c1", "runId": run });
        for (k, v) in extra.as_object().unwrap() { d[k] = v.clone(); }
        t.event(name, &d)
    }

    #[test]
    fn a_turn_streams_with_steps_above_the_answer() {
        let mut t = Thread::default();
        assert_eq!(t.send("build it".into()), ("chat.ask".into(), json!({ "text": "build it", "fresh": false })));
        ev(&mut t, "chat.user", "r1", json!({ "text": "build it" })); // the echo comes before the reply
        t.reply("chat.ask", true, &json!({ "chatId": "c1", "project": "App", "runId": "r1", "queued": false }));
        ev(&mut t, "chat.delta", "r1", json!({ "text": "On **" }));
        ev(&mut t, "chat.delta", "r1", json!({ "text": "it**" }));
        ev(&mut t, "chat.step", "r1", json!({ "stepId": "s1", "agent": "Coder", "status": "running", "task": "\nadd sum\nmore" }));
        assert_eq!(seen(&t), [(Who::You, "build it"), (Who::Step, "▸ Coder: add sum"), (Who::Kaito, "On it")]);
        ev(&mut t, "chat.step", "r1", json!({ "stepId": "s1", "agent": "Coder", "status": "running", "delta": "noise" }));
        ev(&mut t, "chat.step", "r1", json!({ "stepId": "s1", "agent": "Coder", "status": "done", "files": ["a", "b"] }));
        ev(&mut t, "chat.assistant", "r1", json!({ "text": "Done." }));
        assert!(t.running);
        ev(&mut t, "chat.done", "r1", json!({ "ok": true }));
        assert_eq!(seen(&t), [(Who::You, "build it"), (Who::Step, "✓ Coder finished · 2 changed files"), (Who::Kaito, "Done.")]);
        assert!(!t.running);
        assert_eq!(t.headline().as_deref(), Some("Done."));
        assert_eq!(t.send("more".into()).1["chatId"], "c1", "the next message stays in the chat");
    }

    #[test]
    fn a_run_that_fails_before_its_reply_ends() {
        let mut t = Thread::default();
        t.send("x".into());
        ev(&mut t, "chat.user", "r1", json!({ "text": "x" }));
        ev(&mut t, "chat.error", "r1", json!({ "error": "needs_key", "text": "no key" }));
        ev(&mut t, "chat.done", "r1", json!({ "ok": false, "error": "needs_key" }));
        t.reply("chat.ask", true, &json!({ "chatId": "c1", "project": "App", "runId": "r1" }));
        assert!(!t.running, "the late reply does not start it again");
        assert_eq!(t.msgs[1].who, Who::Error);
    }

    #[test]
    fn refused_message_comes_back() {
        let mut t = Thread::default();
        t.send("keep me".into());
        assert_eq!(t.reply("chat.ask", false, &json!("ai_off")).as_deref(), Some("keep me"));
        assert!(!t.running);
        assert_eq!(t.msgs.len(), 1, "only the reason stays");
    }

    #[test]
    fn stop_is_immediate_and_its_tail_is_ignored() {
        let mut t = Thread::default();
        t.send("a".into());
        assert_eq!(t.stop(), None, "not known to the agents yet");
        ev(&mut t, "chat.user", "r1", json!({ "text": "a" }));
        assert_eq!(t.stop(), Some(("chat.cancel".into(), json!({ "chatId": "c1" }))));
        assert!(!t.running);
        t.send("b".into());
        ev(&mut t, "chat.error", "r1", json!({ "error": "cancelled", "text": "" }));
        ev(&mut t, "chat.done", "r1", json!({ "ok": false, "error": "cancelled" }));
        assert!(t.running, "the old run's end does not end the new one");
        assert_eq!(seen(&t), [(Who::You, "a"), (Who::Note, "Stopped"), (Who::You, "b")]);
    }

    #[test]
    fn follows_the_chat_window() {
        let mut t = Thread::default();
        t.reply("chat.latest", true, &json!({ "chatId": "c1", "project": "App", "runId": null, "events": [{ "kind": "user", "text": "hi" }, { "kind": "assistant", "text": "# Yo" }] }));
        assert_eq!(seen(&t), [(Who::You, "hi"), (Who::Kaito, "Yo")]);
        assert!(!ev(&mut t, "chat.user", "r2", json!({ "text": "from the window" })));
        assert!(t.running && t.msgs.len() == 3);
        ev(&mut t, "chat.done", "r2", json!({ "ok": true }));
        assert!(t.event("chat.user", &json!({ "chatId": "c9", "runId": "r3", "text": "elsewhere" })), "another chat: load it");
        t.start_new();
        assert!(!t.event("chat.user", &json!({ "chatId": "c9", "runId": "r4", "text": "elsewhere" })), "but not over a new one");
        assert_eq!(t.send("n".into()).1["fresh"], true);
    }

    #[test]
    fn agents_going_away_ends_the_run() {
        let mut t = Thread::default();
        t.send("a".into());
        t.lost();
        t.lost();
        assert!(!t.running);
        assert_eq!(t.msgs.len(), 2);
    }

    #[test]
    fn markdown_flattens() {
        assert_eq!(flat("## Plan\n\n\n- **one** `x_y`\n  * two\n```rust\nlet a = b * c;\n```\nSee [docs](https://x.y/z) [1] #3"), "Plan\n\n• one x_y\n  • two\nlet a = b * c;\nSee docs [1] #3");
        assert_eq!(flat("| A | B |\n|---|--:|\n| **x** | 1 |\n\n---\n> note"), "A · B\nx · 1\n\nnote");
        assert_eq!(clip(&"é".repeat(5000)).chars().count(), SHORT + MORE.chars().count());
    }

    #[test]
    fn wraps_words_and_long_words_without_losing_text() {
        let f = font(W::Regular, 12.5);
        let s = format!("a few words that need wrapping {} end 🙂", "x".repeat(80));
        let lines = wrap(&s, &f, 120.0);
        assert!(lines.len() > 4);
        assert_eq!(lines.concat(), s);
        for l in &lines { assert!(width(l.trim_end(), &f) <= 121.0, "{l}"); }
        assert_eq!(wrap("a\n\nb", &f, 120.0), ["a", "", "b"]);
    }

    #[test]
    fn scroll_holds_place_while_text_arrives_and_send_returns_to_the_end() {
        let mut t = Thread::default();
        t.send("q".into());
        ev(&mut t, "chat.user", "r1", json!({ "text": "q" }));
        ev(&mut t, "chat.delta", "r1", json!({ "text": "line\n".repeat(40) }));
        let mut s = skia_safe::surfaces::raster_n32_premul((400, 200)).unwrap();
        let r = RectF { x: 0.0, y: 0.0, w: 400.0, h: 150.0 };
        t.paint(s.canvas(), r, 0);
        t.scroll_by(60.0);
        ev(&mut t, "chat.delta", "r1", json!({ "text": "a\nb" }));
        t.paint(s.canvas(), r, 0);
        assert!((t.scrolled() - 60.0 - 2.0 * LINE).abs() < 1.0, "{}", t.scrolled());
        t.scroll_by(1e6);
        t.paint(s.canvas(), r, 0);
        assert!(t.scrolled() < 1e4, "kept inside the text");
        ev(&mut t, "chat.done", "r1", json!({ "ok": true }));
        t.send("again".into());
        assert_eq!(t.scrolled(), 0.0);
    }

    #[test]
    fn errors_read_the_same_in_the_chat_window() {
        let js = include_str!("../../../chat/errors.mjs");
        let theirs = js.split("const HERE").next().unwrap();
        for (code, text) in ERRORS { assert!(theirs.contains(&format!("  {code}: ")) && theirs.contains(text), "{code}"); }
        assert_eq!(theirs.lines().filter(|l| l.starts_with("  ")).count(), ERRORS.len());
        assert_eq!(why("claude_error", "overloaded"), "Claude stopped with an error. overloaded");
        assert_eq!(why("needs_key", "no key"), ERRORS[0].1);
        assert_eq!(why("new_code", ""), "Something went wrong. Try again.");
    }
}
