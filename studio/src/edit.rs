use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub fn width(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}
pub fn plain(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect::<String>()
        .replace('\t', "    ")
}
pub fn clip(s: &str, w: usize) -> String {
    let s = plain(s).replace('\n', " ");
    if width(&s) <= w {
        return s;
    }
    let mut n = 0;
    let mut limited = s
        .graphemes(true)
        .take_while(|c| {
            n += width(c);
            n < w
        })
        .collect::<String>();
    if w > 0 {
        limited.push('…');
    }
    limited
}
pub fn wrap(s: &str, cols: usize) -> Vec<&str> {
    let mut rows = vec![];
    let mut start = 0;
    let mut x = 0;
    for (pos, g) in s.grapheme_indices(true) {
        if g == "\n" {
            rows.push(&s[start..pos]);
            start = pos + 1;
            x = 0;
            continue;
        }
        let size = width(g);
        if x > 0 && x + size > cols {
            rows.push(&s[start..pos]);
            start = pos;
            x = 0;
        }
        x += size;
    }
    rows.push(&s[start..]);
    rows
}

#[derive(Default)]
pub struct Editor {
    pub text: String,
    pub cursor: usize,
    history: Vec<String>,
    index: usize,
    draft: String,
}
impl Editor {
    pub fn history(h: Vec<String>) -> Self {
        Self {
            index: h.len(),
            history: h,
            ..Default::default()
        }
    }
    pub fn submitted(&mut self) {
        if !self.text.is_empty()
            && !self.text.starts_with('/')
            && self.history.last() != Some(&self.text)
        {
            self.history.push(self.text.clone());
        }
        self.clear();
    }
    pub fn set(&mut self, s: String) {
        self.text = s;
        self.cursor = self.text.len();
    }
    pub fn clear(&mut self) {
        self.set(String::new());
        self.draft.clear();
        self.index = self.history.len();
    }
    pub fn before(&self) -> &str {
        &self.text[..self.cursor]
    }
    pub fn insert(&mut self, s: &str) {
        let s = plain(&s.replace("\r\n", "\n").replace('\r', "\n"));
        self.text.insert_str(self.cursor, &s);
        self.cursor += s.len();
    }
    pub fn left(&mut self) {
        self.cursor = self
            .before()
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i);
    }
    pub fn right(&mut self) {
        self.cursor += self.text[self.cursor..]
            .graphemes(true)
            .next()
            .map_or(0, str::len);
    }
    pub fn delete(&mut self, back: bool) {
        let here = self.cursor;
        if back {
            self.left()
        } else {
            self.right()
        }
        self.text
            .replace_range(here.min(self.cursor)..here.max(self.cursor), "");
        self.cursor = self.cursor.min(here);
    }
    pub fn home(&mut self) {
        self.cursor = self.before().rfind('\n').map_or(0, |n| n + 1);
    }
    pub fn end(&mut self) {
        self.cursor += self.text[self.cursor..]
            .find('\n')
            .unwrap_or(self.text.len() - self.cursor);
    }
    pub fn erase(&mut self, word: bool) {
        let end = self.cursor;
        if word {
            while self.before().ends_with(char::is_whitespace) {
                self.left()
            }
            while self.cursor > 0 && !self.before().ends_with(char::is_whitespace) {
                self.left()
            }
        } else {
            self.home();
            if self.cursor == end {
                self.left()
            }
        }
        self.text.replace_range(self.cursor..end, "");
    }
    pub fn vertical(&mut self, up: bool, cols: usize) {
        let (rows, row, col) = self.layout(cols);
        if up && row > 0 || !up && row + 1 < rows.len() {
            let line = rows[if up { row - 1 } else { row + 1 }];
            let offset = line.as_ptr() as usize - self.text.as_ptr() as usize;
            let mut x = 0;
            self.cursor = offset
                + line
                    .graphemes(true)
                    .take_while(|s| {
                        x += width(s);
                        x <= col
                    })
                    .map(str::len)
                    .sum::<usize>();
        } else {
            if self.index == self.history.len() {
                self.draft = self.text.clone();
            }
            if up {
                self.index = self.index.saturating_sub(1)
            } else {
                self.index = (self.index + 1).min(self.history.len())
            }
            self.set(self.history.get(self.index).unwrap_or(&self.draft).clone());
        }
    }
    pub fn layout(&self, cols: usize) -> (Vec<&str>, usize, usize) {
        let rows = wrap(&self.text, cols);
        let offset = |s: &str| s.as_ptr() as usize - self.text.as_ptr() as usize;
        let y = rows
            .iter()
            .rposition(|s| offset(s) <= self.cursor)
            .unwrap_or(0);
        let x = width(&self.text[offset(rows[y])..self.cursor]);
        (rows, y, x)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chinese() {
        let mut ed = Editor::default();
        ed.insert("中文e\u{301}\n文件");
        ed.vertical(true, 10);
        assert_eq!(ed.before(), "中文");
        ed.delete(false);
        assert_eq!(ed.text, "中文\n文件");
        ed.delete(true);
        ed.insert("A");
        assert_eq!(ed.text, "中A\n文件");
    }
    #[test]
    fn width_and_escape() {
        assert_eq!(wrap("中文表\nhi\n", 4), ["中文", "表", "hi", ""]);
        assert_eq!(clip("123中文", 6), "123中…");
        assert!(!plain("\x1b[34m").contains('\x1b'));
    }
    #[test]
    fn draft_survives_history() {
        let mut e = Editor::history(vec!["one".into(), "two".into()]);
        e.insert("自定义");
        e.vertical(true, 70);
        assert_eq!(e.text, "two");
        e.vertical(false, 70);
        assert_eq!(e.text, "自定义");
    }
}
