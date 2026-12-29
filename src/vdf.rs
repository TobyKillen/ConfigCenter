//! A forgiving reader for Valve's KeyValues text format (.vcfg, cs2_video.txt, .vdf).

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

fn tokens(input: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut chars = input.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => {}
            '{' => out.push(Token::Open),
            '}' => out.push(Token::Close),
            '/' if chars.peek() == Some(&'/') => while chars.next_if(|c| *c != '\n').is_some() {},
            '"' => {
                let mut text = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => match chars.next() {
                            Some('n') => text.push('\n'),
                            Some('t') => text.push('\t'),
                            Some(c @ ('"' | '\\')) => text.push(c),
                            Some(c) => text.extend(['\\', c]),
                            None => text.push('\\'),
                        },
                        c => text.push(c),
                    }
                }
                out.push(Token::Text(text));
            }
            c => {
                let mut text = String::from(c);
                while let Some(c) =
                    chars.next_if(|c| !c.is_whitespace() && !matches!(c, '{' | '}' | '"'))
                {
                    text.push(c);
                }
                // Platform conditions such as [$WIN32] carry no data for us.
                if !(text.starts_with('[') && text.ends_with(']')) {
                    out.push(Token::Text(text));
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
    Value::Block(block(&mut tokens(input).into_iter(), 0))
}

#[cfg(test)]
mod tests {
    use super::*;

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
