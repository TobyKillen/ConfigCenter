//! A forgiving reader for Valve's KeyValues text format (.vcfg, cs2_video.txt, .vdf), and an
//! editor that changes single values and leaves every other byte alone.

use std::ops::Range;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(String),
    Block(Vec<(String, Value)>),
}

const MAX_DEPTH: usize = 64;

impl Value {
    pub fn entries(&self) -> &[(String, Value)] {
        match self {
            Value::Block(entries) => entries,
            Value::Text(_) => &[],
        }
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Value::Text(text) => Some(text),
            Value::Block(_) => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.entries()
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v)
    }

    /// Follows a path of nested keys.
    pub fn path(&self, keys: &[&str]) -> Option<&Value> {
        keys.iter().try_fold(self, |value, key| value.get(key))
    }

    /// The text pairs directly inside this block.
    pub fn pairs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries()
            .iter()
            .filter_map(|(k, v)| v.text().map(|text| (k.as_str(), text)))
    }
}

enum Token {
    Text(String),
    Open,
    Close,
}

fn tokens(input: &str) -> Vec<(Token, Range<usize>)> {
    let mut out: Vec<(Token, Range<usize>)> = Vec::new();
    let mut chars = input.chars().peekable();
    let mut at = 0;
    // `next!` keeps `at` as the byte offset after the last character read.
    macro_rules! next {
        () => {
            chars.next().inspect(|c| at += c.len_utf8())
        };
    }
    loop {
        let start = at;
        let Some(c) = next!() else { break };
        match c {
            c if c.is_whitespace() || c == '\u{feff}' => {}
            '{' => out.push((Token::Open, start..at)),
            '}' => out.push((Token::Close, start..at)),
            '/' if chars.peek() == Some(&'/') => {
                while chars.peek().is_some_and(|c| *c != '\n') {
                    next!();
                }
            }
            '"' => {
                let mut text = String::new();
                while let Some(c) = next!() {
                    match c {
                        '"' => break,
                        '\\' => match next!() {
                            Some('n') => text.push('\n'),
                            Some('t') => text.push('\t'),
                            Some(c @ ('"' | '\\')) => text.push(c),
                            Some(c) => text.extend(['\\', c]),
                            None => text.push('\\'),
                        },
                        c => text.push(c),
                    }
                }
                out.push((Token::Text(text), start..at));
            }
            c => {
                let mut text = String::from(c);
                while chars.peek().is_some_and(|c| !c.is_whitespace() && !matches!(c, '{' | '}' | '"')) {
                    text.extend(next!());
                }
                // Platform conditions such as [$WIN32] carry no data for us.
                if !(text.starts_with('[') && text.ends_with(']')) {
                    out.push((Token::Text(text), start..at));
                }
            }
        }
    }
    out
}

/// Parses a whole file. Damaged input gives whatever could be read before the damage.
pub fn parse(input: &str) -> Value {
    fn block(tokens: &mut impl Iterator<Item = Token>, depth: usize) -> Vec<(String, Value)> {
        let mut entries = Vec::new();
        let mut key: Option<String> = None;
        while let Some(token) = tokens.next() {
            match (token, key.take()) {
                (Token::Text(text), None) => key = Some(text),
                (Token::Text(text), Some(k)) => entries.push((k, Value::Text(text))),
                (Token::Open, _) if depth >= MAX_DEPTH => break,
                (Token::Open, k) => {
                    let inner = block(tokens, depth + 1);
                    entries.push((k.unwrap_or_default(), Value::Block(inner)));
                }
                (Token::Close, _) => break,
            }
        }
        entries
    }
    Value::Block(block(&mut tokens(input).into_iter().map(|(token, _)| token), 0))
}

/// Sets one value inside the block at `path`, or removes it when `value` is `None`. `matches`
/// picks the key; `key` is only used when the value has to be added. Gives `None` when the
/// file has no such block or is damaged, so the caller never writes a guess.
pub fn edit(
    input: &str,
    path: &[&str],
    key: &str,
    matches: impl Fn(&str) -> bool,
    value: Option<&str>,
) -> Option<String> {
    let quote = |text: &str| format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""));
    let mut stack: Vec<String> = Vec::new();
    let mut pending: Option<(String, usize)> = None;
    let mut changes: Vec<(Range<usize>, String)> = Vec::new();
    let mut block: Option<(usize, usize)> = None;
    let mut opened = None;
    let inside = |stack: &[String]| {
        stack.len() == path.len() && stack.iter().zip(path).all(|(a, b)| a.eq_ignore_ascii_case(b))
    };
    for (token, range) in tokens(input) {
        match (token, pending.take()) {
            (Token::Text(text), None) => pending = Some((text, range.start)),
            (Token::Text(_), Some((name, start))) => {
                if inside(&stack) && matches(&name) {
                    changes.push(match value {
                        Some(value) => (range, quote(value)),
                        None => (whole_line(input, start..range.end), String::new()),
                    });
                }
            }
            (Token::Open, name) => {
                stack.push(name.map(|(name, _)| name).unwrap_or_default());
                if inside(&stack) && block.is_none() {
                    opened = Some(range.end);
                }
            }
            (Token::Close, _) => {
                if inside(&stack)
                    && let Some(open) = opened.take()
                {
                    block = Some((open, range.start));
                }
                stack.pop()?;
            }
        }
    }
    let (open, _) = block.filter(|_| stack.is_empty())?;
    if changes.is_empty()
        && let Some(value) = value
    {
        let newline = if input.contains("\r\n") { "\r\n" } else { "\n" };
        let line = format!("{newline}{}{}\t\t{}", "\t".repeat(path.len()), quote(key), quote(value));
        changes.push((open..open, line));
    }
    let mut output = input.to_owned();
    for (range, text) in changes.into_iter().rev() {
        output.replace_range(range, &text);
    }
    Some(output)
}

/// Widens a range to its full line when nothing else is on it.
fn whole_line(input: &str, range: Range<usize>) -> Range<usize> {
    let start = input[..range.start].rfind('\n').map_or(0, |i| i + 1);
    let end = input[range.end..].find('\n').map_or(input.len(), |i| range.end + i + 1);
    let alone = input[start..range.start].trim().is_empty() && input[range.end..end].trim().is_empty();
    if alone { start..end } else { range }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_only_the_value_asked_for() {
        let file = "\u{feff}// é\r\n\"a\"\r\n{\r\n\t\"b\"\r\n\t{\r\n\t\t\"x$2\"\t\t\"1\"\r\n\t\t\"y\"\t\t\"2\"\r\n\t}\r\n\t\"y\"\t\t\"3\"\r\n}\r\n";
        let set = |key: &str, value| edit(file, &["a", "b"], key, |k| k == key, value);
        assert_eq!(set("x$2", Some("9")).unwrap(), file.replace("\"1\"", "\"9\""));
        assert_eq!(set("y", Some("a \"q\" \\")).unwrap(), file.replace("\"2\"", r#""a \"q\" \\""#));
        assert_eq!(set("y", None).unwrap(), file.replace("\t\t\"y\"\t\t\"2\"\r\n", ""));
        let added = set("new", Some("5")).unwrap();
        assert_eq!(parse(&added).path(&["a", "b", "new"]).unwrap().text(), Some("5"));
        assert_eq!(added.replace("\r\n\t\t\"new\"\t\t\"5\"", ""), file);
        assert_eq!(edit(file, &["a", "nope"], "y", |k| k == "y", Some("1")), None);
        assert_eq!(edit("\"a\" { \"y\" \"1\"", &["a"], "y", |k| k == "y", Some("2")), None);
    }

    #[test]
    fn nested_blocks_comments_and_escapes() {
        let v = parse(
            "// hi\n\"config\" { \"bindings\" { \"k\" \"say \\\"hi\\\"; drop\" } path \"C:\\\\Games\" }",
        );
        let keys = v.path(&["config", "bindings"]).unwrap();
        assert_eq!(keys.get("K").unwrap().text(), Some("say \"hi\"; drop"));
        assert_eq!(v.path(&["config", "path"]).unwrap().text(), Some("C:\\Games"));
    }

    #[test]
    fn damaged_files_do_not_panic() {
        for text in ["", "\"a", "{{{", "}}}\"a\" \"b\"", "\"a\" {\"b\" \"c\"", "\"x\\"] {
            parse(text);
        }
        parse(&"{".repeat(100_000));
        assert_eq!(parse("\"a\" { \"b\" \"c\"").path(&["a", "b"]).unwrap().text(), Some("c"));
    }
}
