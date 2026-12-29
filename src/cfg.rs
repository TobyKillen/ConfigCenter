//! Reads and rewrites console scripts such as `autoexec.cfg`.

use crate::keys;
use std::{
    collections::BTreeMap,
    ops::Range,
    path::{Component, Path, PathBuf},
};

const AUTOEXEC: &str = "autoexec.cfg";
const MAX_DEPTH: usize = 4;

/// One console command: its words, and where it sits in the text.
#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    pub words: Vec<String>,
    pub span: Range<usize>,
}

impl Statement {
    fn is(&self, name: &str) -> bool {
        self.words[0].eq_ignore_ascii_case(name)
    }

    /// The key and command, if this is a bind.
    pub fn bind(&self) -> Option<(&str, String)> {
        match &self.words[1..] {
            [key, command @ ..] if self.is("bind") && !command.is_empty() => Some((key, command.join(" "))),
            _ => None,
        }
    }
}

fn bom(text: &str) -> usize {
    if text.starts_with('\u{feff}') { '\u{feff}'.len_utf8() } else { 0 }
}

/// Splits console text into commands, honouring quotes, `;` and `//` comments.
pub fn statements(text: &str) -> Vec<Statement> {
    let mut all = Vec::new();
    let mut at = bom(text);
    for full in text[at..].split_inclusive('\n') {
        let line = full.trim_end_matches(['\r', '\n']);
        let (mut words, mut word, mut quoted, mut open) = (Vec::new(), String::new(), false, false);
        let (mut start, mut end) = (None, 0);
        let mut finish = |words: &mut Vec<String>, start: &mut Option<usize>, end: usize| {
            if let Some(start) = start.take() {
                all.push(Statement { words: std::mem::take(words), span: start..end });
            }
        };
        let mut chars = line.char_indices().peekable();
        while let Some((i, c)) = chars.next() {
            let i = at + i;
            if !quoted && c == '/' && chars.peek().is_some_and(|(_, c)| *c == '/') {
                break;
            }
            if !quoted && (c == ';' || c.is_whitespace()) {
                if open {
                    words.push(std::mem::take(&mut word));
                    open = false;
                }
                if c == ';' {
                    finish(&mut words, &mut start, end);
                }
                continue;
            }
            start.get_or_insert(i);
            end = i + c.len_utf8();
            open = true;
            if c == '"' {
                quoted = !quoted;
            } else {
                word.push(c);
            }
        }
        if open {
            words.push(word);
        }
        finish(&mut words, &mut start, end);
        at += full.len();
    }
    all
}

/// Takes one command out, and its whole line if nothing else is on it.
fn remove(text: &mut String, span: Range<usize>) {
    let line_start = text[..span.start].rfind('\n').map_or(bom(text), |i| i + 1);
    let line_end = text[span.end..].find('\n').map_or(text.len(), |i| span.end + i + 1);
    let before = text[line_start..span.start].trim_end();
    let after = &text[span.end..line_end];
    let rest = after.trim();
    let range = if before.is_empty() && (rest.is_empty() || rest == ";" || rest.starts_with("//")) {
        line_start..line_end
    } else if rest.starts_with(';') {
        let gap = after.find(';').unwrap_or(0) + 1;
        let next = &after[gap..];
        let spaces = next.len() - next.trim_start_matches([' ', '\t']).len();
        span.start..span.end + gap + spaces
    } else {
        line_start + before.trim_end_matches(';').len()..span.end
    };
    text.replace_range(range, "");
}

/// What the scripts leave a key doing.
#[derive(Debug, PartialEq)]
enum Fate {
    Untouched,
    Unbound,
    Bound(String),
}

/// `autoexec.cfg` and every script it runs, by path relative to the cfg folder.
#[derive(Debug, Default, Clone)]
pub struct Scripts {
    pub files: BTreeMap<PathBuf, String>,
}

impl Scripts {
    pub fn load<E>(read: impl Fn(&Path) -> Result<Option<String>, E>) -> Result<Scripts, E> {
        let mut files = BTreeMap::new();
        let mut waiting = vec![(PathBuf::from(AUTOEXEC), 0)];
        while let Some((path, depth)) = waiting.pop() {
            if files.contains_key(&path) {
                continue;
            }
            let Some(text) = read(&path)? else { continue };
            if depth < MAX_DEPTH {
                waiting.extend(statements(&text).iter().filter_map(target).map(|path| (path, depth + 1)));
            }
            files.insert(path, text);
        }
        Ok(Scripts { files })
    }

    /// Visits every command in the order the game runs them.
    pub fn run(&self, visit: &mut impl FnMut(&Path, &Statement)) {
        self.run_file(Path::new(AUTOEXEC), 0, visit);
    }

    fn run_file(&self, path: &Path, depth: usize, visit: &mut impl FnMut(&Path, &Statement)) {
        for statement in self.files.get(path).iter().flat_map(|text| statements(text)) {
            visit(path, &statement);
            if depth < MAX_DEPTH
                && let Some(path) = target(&statement)
            {
                self.run_file(&path, depth + 1, visit);
            }
        }
    }

    fn fate(&self, key: &str) -> Fate {
        let mut fate = Fate::Untouched;
        self.run(&mut |_, s| match s.bind() {
            Some((k, command)) if keys::same(k, key) => fate = Fate::Bound(command),
            _ if s.is("unbindall") => fate = Fate::Unbound,
            _ if s.is("unbind") && s.words.get(1).is_some_and(|k| keys::same(k, key)) => fate = Fate::Unbound,
            _ => {}
        });
        fate
    }

    /// Makes these scripts leave `key` with `command`, or unbound.
    pub fn set_bind(&mut self, key: &str, command: Option<&str>) {
        let line = command.map(|command| format!("bind \"{}\" \"{command}\"", keys::file_name(key)));
        for text in self.files.values_mut() {
            for statement in statements(text).into_iter().rev() {
                if statement.bind().is_some_and(|(k, _)| keys::same(k, key)) {
                    match &line {
                        Some(line) => text.replace_range(statement.span, line),
                        None => remove(text, statement.span),
                    }
                }
            }
        }
        // A script that clears binds would also clear this one, so it has to go in there too.
        if let (Some(line), Some(command)) = (line, command)
            && !matches!(self.fate(key), Fate::Untouched)
            && self.fate(key) != Fate::Bound(command.to_owned())
            && let Some(text) = self.files.get_mut(Path::new(AUTOEXEC))
        {
            let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
            if !text.is_empty() && !text.ends_with('\n') {
                text.push_str(end);
            }
            text.push_str(&line);
            text.push_str(end);
        }
    }
}

/// The script an `exec` command runs, if it stays inside the cfg folder.
fn target(statement: &Statement) -> Option<PathBuf> {
    let name = statement.words.get(1).filter(|_| statement.is("exec"))?.replace('\\', "/");
    let mut path: PathBuf = name.split('/').filter(|part| !part.is_empty() && *part != ".").collect();
    if path.extension().is_none() {
        path.set_extension("cfg");
    }
    let inside = path.components().all(|part| matches!(part, Component::Normal(_)));
    (inside && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("cfg"))).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scripts(files: &[(&str, &str)]) -> Scripts {
        Scripts { files: files.iter().map(|(p, t)| (PathBuf::from(p), t.to_string())).collect() }
    }

    fn after(text: &str, key: &str, command: Option<&str>) -> String {
        let mut s = scripts(&[(AUTOEXEC, text)]);
        s.set_bind(key, command);
        s.files[Path::new(AUTOEXEC)].clone()
    }

    #[test]
    fn spans_cover_each_command() {
        let text = "\u{feff}bind x \"a; b // c\" ; echo é // hi\r\n  sensitivity 1";
        let all = statements(text);
        let parts: Vec<&str> = all.iter().map(|s| &text[s.span.clone()]).collect();
        assert_eq!(parts, ["bind x \"a; b // c\"", "echo é", "sensitivity 1"]);
        assert_eq!(all[0].bind(), Some(("x", "a; b // c".to_owned())));
    }

    #[test]
    fn unbinding_removes_only_that_bind() {
        assert_eq!(after("a 1\r\nbind j drop // x\r\nb 2\r\n", "J", None), "a 1\r\nb 2\r\n");
        assert_eq!(after("a 1; bind j drop; b 2", "j", None), "a 1; b 2");
        assert_eq!(after("a 1; bind j drop", "j", None), "a 1");
        assert_eq!(after("bind j drop; b 2", "j", None), "b 2");
        assert_eq!(after("bind j x\nbind k y\nbind J z", "j", None), "bind k y\n");
        assert_eq!(after("alias t \"bind j drop\"\n", "j", None), "alias t \"bind j drop\"\n");
        assert_eq!(after("\u{feff}bind j x\nb 2", "j", None), "\u{feff}b 2");
    }

    #[test]
    fn rebinding_survives_the_script() {
        assert_eq!(after("bind j drop // x\n", "j", Some("say hi")), "bind \"j\" \"say hi\" // x\n");
        // The account's own file is enough when the script leaves the key alone.
        assert_eq!(after("fps_max 0\n", "j", Some("drop")), "fps_max 0\n");
        assert_eq!(after("unbindall\r\nbind k x", "F5", Some("drop")), "unbindall\r\nbind k x\r\nbind \"F5\" \"drop\"\r\n");
        assert_eq!(after("unbind j", "j", Some("drop")), "unbind j\nbind \"j\" \"drop\"\n");
    }

    #[test]
    fn follows_exec() {
        let disk = scripts(&[(AUTOEXEC, "exec my/binds; exec ../../secret; exec autoexec"), ("my/binds.cfg", "bind j drop\n")]);
        let mut s = Scripts::load(|p| Ok::<_, ()>(disk.files.get(p).cloned())).unwrap();
        assert_eq!(s.files.len(), 2);
        assert_eq!(s.fate("j"), Fate::Bound("drop".into()));
        s.set_bind("j", None);
        assert_eq!(s.files[Path::new("my/binds.cfg")], "");
    }
}
