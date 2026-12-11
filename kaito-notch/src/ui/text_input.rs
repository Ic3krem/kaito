//! Single-line text field model: caret, selection, clipboard ops, undo. Positions are char indices.
#[derive(Clone, Debug, Default)]
pub struct TextInput {
    chars: Vec<char>,
    caret: usize,
    anchor: Option<usize>,
    max: usize,
    undo: Vec<(Vec<char>, usize)>,
}

impl TextInput {
    pub fn new(max: usize) -> Self { TextInput { max, ..Default::default() } }
    pub fn text(&self) -> String { self.chars.iter().collect() }
    pub fn caret(&self) -> usize { self.caret }
    pub fn is_empty(&self) -> bool { self.chars.is_empty() }

    /// Selected range (start, end), if any.
    pub fn selection(&self) -> Option<(usize, usize)> {
        self.anchor.filter(|a| *a != self.caret).map(|a| (a.min(self.caret), a.max(self.caret)))
    }

    fn snapshot(&mut self) {
        self.undo.push((self.chars.clone(), self.caret));
        if self.undo.len() > 50 { self.undo.remove(0); }
    }

    fn delete_selection(&mut self) -> bool {
        if let Some((s, e)) = self.selection() {
            self.chars.drain(s..e);
            self.caret = s;
            self.anchor = None;
            true
        } else {
            self.anchor = None;
            false
        }
    }

    /// Type or paste text: control characters become spaces; the field never exceeds `max` chars.
    pub fn insert(&mut self, s: &str) {
        self.snapshot();
        self.delete_selection();
        let room = self.max.saturating_sub(self.chars.len());
        let mut add: Vec<char> = Vec::new();
        let mut prev_cr = false;
        for ch in s.chars() {
            if ch == '\n' && prev_cr { prev_cr = false; continue; }
            prev_cr = ch == '\r';
            add.push(if ch.is_control() { ' ' } else { ch });
        }
        add.truncate(room);
        let n = add.len();
        self.chars.splice(self.caret..self.caret, add);
        self.caret += n;
    }

    pub fn paste(&mut self, s: &str) { self.insert(s) }

    pub fn backspace(&mut self) {
        self.snapshot();
        if !self.delete_selection() && self.caret > 0 {
            self.caret -= 1;
            self.chars.remove(self.caret);
        }
    }

    pub fn delete(&mut self) {
        self.snapshot();
        if !self.delete_selection() && self.caret < self.chars.len() {
            self.chars.remove(self.caret);
        }
    }

    fn mv(&mut self, to: usize, select: bool) {
        if select { self.anchor.get_or_insert(self.caret); } else { self.anchor = None; }
        self.caret = to.min(self.chars.len());
    }
    pub fn left(&mut self, select: bool) { let to = self.caret.saturating_sub(1); self.mv(to, select) }
    pub fn right(&mut self, select: bool) { let to = self.caret + 1; self.mv(to, select) }
    pub fn home(&mut self) { self.mv(0, false) }
    pub fn end(&mut self) { let n = self.chars.len(); self.mv(n, false) }
    pub fn home_select(&mut self, select: bool) { self.mv(0, select) }
    pub fn end_select(&mut self, select: bool) { let n = self.chars.len(); self.mv(n, select) }

    /// Ctrl+Left/Right: jump to the start of the previous/next word.
    pub fn word_left(&mut self, select: bool) {
        let mut i = self.caret;
        while i > 0 && self.chars[i - 1] == ' ' { i -= 1; }
        while i > 0 && self.chars[i - 1] != ' ' { i -= 1; }
        self.mv(i, select)
    }
    pub fn word_right(&mut self, select: bool) {
        let n = self.chars.len();
        let mut i = self.caret;
        while i < n && self.chars[i] != ' ' { i += 1; }
        while i < n && self.chars[i] == ' ' { i += 1; }
        self.mv(i, select)
    }

    pub fn select_all(&mut self) {
        self.anchor = Some(0);
        self.caret = self.chars.len();
    }

    pub fn copy(&self) -> String {
        self.selection().map(|(s, e)| self.chars[s..e].iter().collect()).unwrap_or_default()
    }

    pub fn cut(&mut self) -> String {
        let out = self.copy();
        if !out.is_empty() {
            self.snapshot();
            self.delete_selection();
        }
        out
    }

    pub fn undo(&mut self) {
        if let Some((c, caret)) = self.undo.pop() {
            self.chars = c;
            self.caret = caret;
            self.anchor = None;
        }
    }

    /// Clear after submit; returns the trimmed text.
    pub fn take(&mut self) -> String {
        let t = self.text().trim().to_string();
        *self = TextInput::new(self.max);
        t
    }

    /// Prefix up to char index `i` (for measuring caret and selection positions).
    pub fn prefix(&self, i: usize) -> String { self.chars[..i.min(self.chars.len())].iter().collect() }
}
