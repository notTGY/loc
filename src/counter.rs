//! State-machine `code` / `comment` / `blank` line counter.

use crate::language::{Language, StringFamily, Syntax};
use serde::Serialize;

/// Per-file or aggregated line counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct LineStats {
    pub blank: u64,
    pub comment: u64,
    pub code: u64,
}

impl LineStats {
    pub fn add(&mut self, other: Self) {
        self.blank += other.blank;
        self.comment += other.comment;
        self.code += other.code;
    }

    pub fn total(self) -> u64 {
        self.blank + self.comment + self.code
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineClass {
    Blank,
    Comment,
    Code,
}

#[derive(Debug, Clone)]
enum State {
    Normal,
    Block {
        start: &'static str,
        end: &'static str,
        depth: u32,
        nested: bool,
    },
    LuaLong {
        eq: usize,
        comment: bool,
    },
    String(StringState),
}

#[derive(Debug, Clone)]
enum StringState {
    Delimited {
        end: std::borrow::Cow<'static, str>,
        escape: Option<char>,
        multiline: bool,
        doubled_quote: Option<char>,
    },
    RustRaw {
        hashes: usize,
    },
}

/// Count `code`, `comment`, and `blank` lines in `source` using `language` syntax.
pub fn count_source(language: Language, source: &str) -> LineStats {
    count_with_syntax(language.syntax(), source)
}

/// Count lines using an explicit syntax table.
pub(crate) fn count_with_syntax(syntax: Syntax, source: &str) -> LineStats {
    let mut stats = LineStats::default();
    let mut state = State::Normal;
    let source = source.strip_prefix('\u{FEFF}').unwrap_or(source);

    for raw_line in source.lines() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        match classify_line(line, syntax, &mut state) {
            LineClass::Blank => stats.blank += 1,
            LineClass::Comment => stats.comment += 1,
            LineClass::Code => stats.code += 1,
        }
    }

    stats
}

fn classify_line(line: &str, syntax: Syntax, state: &mut State) -> LineClass {
    let mut saw_code = matches!(
        state,
        State::String(_) | State::LuaLong { comment: false, .. }
    );
    let mut saw_comment = matches!(
        state,
        State::Block { .. } | State::LuaLong { comment: true, .. }
    );
    let mut i = 0;

    while i < line.len() {
        match state {
            State::LuaLong { eq, comment } => {
                if *comment {
                    saw_comment = true;
                } else {
                    saw_code = true;
                }
                if let Some(end_len) = lua_long_close_at(line, i, *eq) {
                    i += end_len;
                    *state = State::Normal;
                    continue;
                }
                i += char_len(line, i);
            }
            State::Block { .. } => {
                saw_comment = true;
                let (start, end, nested) = match state {
                    State::Block {
                        start, end, nested, ..
                    } => (*start, *end, *nested),
                    _ => unreachable!(),
                };
                if nested && starts_with_at(line, i, start) {
                    if let State::Block { depth, .. } = state {
                        *depth += 1;
                    }
                    i += start.len();
                    continue;
                }
                if starts_with_at(line, i, end) {
                    let finished = if let State::Block { depth, .. } = state {
                        *depth -= 1;
                        *depth == 0
                    } else {
                        false
                    };
                    i += end.len();
                    if finished {
                        *state = State::Normal;
                    }
                    continue;
                }
                i += char_len(line, i);
            }
            State::String(_) => {
                saw_code = true;
                i = advance_in_string(line, i, state);
            }
            State::Normal => {
                match try_start_construct(line, i, syntax, state) {
                    ConstructStart::None => {}
                    ConstructStart::LineComment => {
                        saw_comment = true;
                        break;
                    }
                    ConstructStart::Block(next) => {
                        saw_comment = true;
                        i = next;
                        continue;
                    }
                    ConstructStart::String(next) => {
                        saw_code = true;
                        i = next;
                        continue;
                    }
                }

                let ch = char_at(line, i);
                if !ch.is_whitespace() {
                    saw_code = true;
                }
                i += ch.len_utf8();
            }
        }
    }

    if let State::String(StringState::Delimited {
        multiline: false,
        escape,
        ..
    }) = state
    {
        if !line_continues_with_escape(line, *escape) {
            *state = State::Normal;
        }
    }

    if !saw_code && !saw_comment {
        LineClass::Blank
    } else if saw_code {
        LineClass::Code
    } else {
        LineClass::Comment
    }
}

enum ConstructStart {
    None,
    LineComment,
    Block(usize),
    String(usize),
}

fn try_start_construct(line: &str, i: usize, syntax: Syntax, state: &mut State) -> ConstructStart {
    if let Some(next) = try_start_string(line, i, syntax.strings, state) {
        return ConstructStart::String(next);
    }

    if syntax.strings == StringFamily::Lua && starts_with_at(line, i, "--") {
        if let Some((eq, prefix_len)) = lua_long_open_at(line, i + 2) {
            *state = State::LuaLong { eq, comment: true };
            return ConstructStart::Block(i + 2 + prefix_len);
        }
        return ConstructStart::LineComment;
    }

    for block in syntax.blocks {
        if block.line_start_only && !is_line_start_token(line, i) {
            continue;
        }
        if starts_with_at(line, i, block.start) {
            *state = State::Block {
                start: block.start,
                end: block.end,
                depth: 1,
                nested: syntax.nested_blocks,
            };
            return ConstructStart::Block(i + block.start.len());
        }
    }

    for marker in syntax.line_comments {
        if starts_with_at(line, i, marker) {
            return ConstructStart::LineComment;
        }
    }

    ConstructStart::None
}

fn try_start_string(
    line: &str,
    i: usize,
    family: StringFamily,
    state: &mut State,
) -> Option<usize> {
    match family {
        StringFamily::None => None,
        StringFamily::Quotes => start_quoted(line, i, state, true, false),
        StringFamily::Json => start_json_string(line, i, state),
        StringFamily::CLike => start_c_like(line, i, state, QuoteStyle::CharLiteral),
        StringFamily::Cpp => start_cpp(line, i, state),
        StringFamily::Go => start_go(line, i, state),
        StringFamily::Java => start_java(line, i, state),
        StringFamily::JavaScript => start_javascript(line, i, state),
        StringFamily::Swift => start_swift(line, i, state),
        StringFamily::Rust => start_rust(line, i, state),
        StringFamily::Python => start_python(line, i, state),
        StringFamily::Ruby => start_quoted(line, i, state, true, true),
        StringFamily::Sql => start_sql(line, i, state),
        StringFamily::Nix => start_nix(line, i, state),
        StringFamily::Toml => start_toml(line, i, state),
        StringFamily::Shell => start_shell(line, i, state),
        StringFamily::Yaml => start_quoted(line, i, state, true, true),
        StringFamily::Lua => start_lua(line, i, state),
    }
}

fn start_json_string(line: &str, i: usize, state: &mut State) -> Option<usize> {
    if starts_with_at(line, i, "\"") {
        *state = delimited("\"", Some('\\'), false, None);
        Some(i + 1)
    } else {
        None
    }
}

fn start_quoted(
    line: &str,
    i: usize,
    state: &mut State,
    escapes: bool,
    multiline: bool,
) -> Option<usize> {
    if starts_with_at(line, i, "\"") {
        *state = delimited("\"", escapes.then_some('\\'), multiline, None);
        Some(i + 1)
    } else if starts_with_at(line, i, "'") {
        *state = delimited("'", escapes.then_some('\\'), multiline, None);
        Some(i + 1)
    } else {
        None
    }
}

#[derive(Clone, Copy)]
enum QuoteStyle {
    CharLiteral,
    JavaTextBlock,
    JavaScript,
}

fn start_c_like(line: &str, i: usize, state: &mut State, style: QuoteStyle) -> Option<usize> {
    if matches!(style, QuoteStyle::JavaTextBlock) && starts_with_at(line, i, "\"\"\"") {
        *state = delimited("\"\"\"", Some('\\'), true, None);
        return Some(i + 3);
    }
    if matches!(style, QuoteStyle::JavaScript) && starts_with_at(line, i, "`") {
        *state = delimited("`", Some('\\'), true, None);
        return Some(i + 1);
    }
    if starts_with_at(line, i, "\"") {
        *state = delimited("\"", Some('\\'), false, None);
        return Some(i + 1);
    }
    if starts_with_at(line, i, "'") {
        if matches!(style, QuoteStyle::JavaScript) {
            *state = delimited("'", Some('\\'), false, None);
            return Some(i + 1);
        }
        if is_char_literal_start(line, i) {
            *state = delimited("'", Some('\\'), false, None);
            return Some(i + 1);
        }
        // Lifetime / label / apostrophe: treat as code, do not enter a string.
        return None;
    }
    None
}

fn start_cpp(line: &str, i: usize, state: &mut State) -> Option<usize> {
    if let Some((prefix_len, delim)) = cpp_raw_string(line, i) {
        *state = State::String(StringState::Delimited {
            end: std::borrow::Cow::Owned(format!("){delim}\"")),
            escape: None,
            multiline: true,
            doubled_quote: None,
        });
        return Some(i + prefix_len);
    }
    start_c_like(line, i, state, QuoteStyle::CharLiteral)
}

fn start_go(line: &str, i: usize, state: &mut State) -> Option<usize> {
    if starts_with_at(line, i, "`") {
        *state = delimited("`", None, true, None);
        return Some(i + 1);
    }
    start_c_like(line, i, state, QuoteStyle::CharLiteral)
}

fn start_java(line: &str, i: usize, state: &mut State) -> Option<usize> {
    start_c_like(line, i, state, QuoteStyle::JavaTextBlock)
}

fn start_javascript(line: &str, i: usize, state: &mut State) -> Option<usize> {
    start_c_like(line, i, state, QuoteStyle::JavaScript)
}

fn start_swift(line: &str, i: usize, state: &mut State) -> Option<usize> {
    if starts_with_at(line, i, "\"\"\"") {
        *state = delimited("\"\"\"", Some('\\'), true, None);
        return Some(i + 3);
    }
    start_c_like(line, i, state, QuoteStyle::CharLiteral)
}

fn start_rust(line: &str, i: usize, state: &mut State) -> Option<usize> {
    if let Some((prefix_len, hashes)) = rust_raw_string(line, i) {
        *state = State::String(StringState::RustRaw { hashes });
        return Some(i + prefix_len);
    }
    if starts_with_at(line, i, "\"") {
        *state = delimited("\"", Some('\\'), true, None);
        return Some(i + 1);
    }
    if starts_with_at(line, i, "'") && is_char_literal_start(line, i) {
        *state = delimited("'", Some('\\'), false, None);
        return Some(i + 1);
    }
    None
}

fn start_python(line: &str, i: usize, state: &mut State) -> Option<usize> {
    let prefix_len = python_string_prefix_len(line, i);
    let quote_at = i + prefix_len;
    if starts_with_at(line, quote_at, "\"\"\"") {
        *state = delimited("\"\"\"", Some('\\'), true, None);
        return Some(quote_at + 3);
    }
    if starts_with_at(line, quote_at, "'''") {
        *state = delimited("'''", Some('\\'), true, None);
        return Some(quote_at + 3);
    }
    if starts_with_at(line, quote_at, "\"") {
        *state = delimited("\"", Some('\\'), false, None);
        return Some(quote_at + 1);
    }
    if starts_with_at(line, quote_at, "'") {
        *state = delimited("'", Some('\\'), false, None);
        return Some(quote_at + 1);
    }
    None
}

fn start_sql(line: &str, i: usize, state: &mut State) -> Option<usize> {
    if starts_with_at(line, i, "'") {
        *state = delimited("'", None, true, Some('\''));
        return Some(i + 1);
    }
    if starts_with_at(line, i, "\"") {
        *state = delimited("\"", None, true, Some('"'));
        return Some(i + 1);
    }
    None
}

fn start_nix(line: &str, i: usize, state: &mut State) -> Option<usize> {
    if starts_with_at(line, i, "''") {
        *state = delimited("''", None, true, None);
        return Some(i + 2);
    }
    if starts_with_at(line, i, "\"") {
        *state = delimited("\"", Some('\\'), true, None);
        return Some(i + 1);
    }
    None
}

fn start_toml(line: &str, i: usize, state: &mut State) -> Option<usize> {
    if starts_with_at(line, i, "\"\"\"") {
        *state = delimited("\"\"\"", Some('\\'), true, None);
        return Some(i + 3);
    }
    if starts_with_at(line, i, "'''") {
        *state = delimited("'''", None, true, None);
        return Some(i + 3);
    }
    if starts_with_at(line, i, "\"") {
        *state = delimited("\"", Some('\\'), false, None);
        return Some(i + 1);
    }
    if starts_with_at(line, i, "'") {
        *state = delimited("'", None, false, None);
        return Some(i + 1);
    }
    None
}

fn start_shell(line: &str, i: usize, state: &mut State) -> Option<usize> {
    if starts_with_at(line, i, "\"") {
        *state = delimited("\"", Some('\\'), true, None);
        return Some(i + 1);
    }
    if starts_with_at(line, i, "'") {
        *state = delimited("'", None, true, None);
        return Some(i + 1);
    }
    None
}

fn start_lua(line: &str, i: usize, state: &mut State) -> Option<usize> {
    if let Some((eq, prefix_len)) = lua_long_open_at(line, i) {
        *state = State::LuaLong { eq, comment: false };
        return Some(i + prefix_len);
    }
    start_quoted(line, i, state, true, false)
}

fn delimited(
    end: &'static str,
    escape: Option<char>,
    multiline: bool,
    doubled_quote: Option<char>,
) -> State {
    State::String(StringState::Delimited {
        end: std::borrow::Cow::Borrowed(end),
        escape,
        multiline,
        doubled_quote,
    })
}

fn advance_in_string(line: &str, i: usize, state: &mut State) -> usize {
    match state {
        State::String(StringState::RustRaw { hashes }) => {
            let hashes = *hashes;
            if line.as_bytes().get(i) == Some(&b'"') {
                let after = i + 1;
                let found = line[after..]
                    .bytes()
                    .take(hashes)
                    .filter(|b| *b == b'#')
                    .count();
                if found == hashes {
                    *state = State::Normal;
                    return after + hashes;
                }
            }
            i + char_len(line, i)
        }
        State::String(StringState::Delimited {
            end,
            escape,
            doubled_quote,
            ..
        }) => {
            if let Some(esc) = *escape {
                if char_at(line, i) == esc {
                    let next = i + esc.len_utf8();
                    if next < line.len() {
                        return next + char_len(line, next);
                    }
                    return line.len();
                }
            }
            if let Some(q) = *doubled_quote {
                if char_at(line, i) == q {
                    let next = i + q.len_utf8();
                    if char_at(line, next) == q {
                        return next + q.len_utf8();
                    }
                    *state = State::Normal;
                    return next;
                }
            } else {
                let end_len = end.len();
                let matched = starts_with_at(line, i, end);
                if matched {
                    *state = State::Normal;
                    return i + end_len;
                }
            }
            i + char_len(line, i)
        }
        _ => i + char_len(line, i),
    }
}

fn line_continues_with_escape(line: &str, escape: Option<char>) -> bool {
    let Some('\\') = escape else {
        return false;
    };
    let trailing = line
        .as_bytes()
        .iter()
        .rev()
        .take_while(|b| **b == b'\\')
        .count();
    trailing % 2 == 1
}

fn lua_long_open_at(line: &str, i: usize) -> Option<(usize, usize)> {
    if line.as_bytes().get(i) != Some(&b'[') {
        return None;
    }
    let mut j = i + 1;
    let mut eq = 0;
    while line.as_bytes().get(j) == Some(&b'=') {
        eq += 1;
        j += 1;
    }
    if line.as_bytes().get(j) == Some(&b'[') {
        Some((eq, j + 1 - i))
    } else {
        None
    }
}

fn lua_long_close_at(line: &str, i: usize, eq: usize) -> Option<usize> {
    if line.as_bytes().get(i) != Some(&b']') {
        return None;
    }
    let mut j = i + 1;
    for _ in 0..eq {
        if line.as_bytes().get(j) != Some(&b'=') {
            return None;
        }
        j += 1;
    }
    if line.as_bytes().get(j) == Some(&b']') {
        Some(j + 1 - i)
    } else {
        None
    }
}

fn rust_raw_string(line: &str, i: usize) -> Option<(usize, usize)> {
    if i > 0 && is_ident_byte(line.as_bytes()[i - 1]) {
        return None;
    }
    let rest = &line[i..];
    let prefix = if rest.starts_with("br") {
        2
    } else if rest.starts_with('r') {
        1
    } else {
        return None;
    };
    let after_prefix = &rest[prefix..];
    let hashes = after_prefix.bytes().take_while(|b| *b == b'#').count();
    if after_prefix.as_bytes().get(hashes) == Some(&b'"') {
        Some((prefix + hashes + 1, hashes))
    } else {
        None
    }
}

fn cpp_raw_string(line: &str, i: usize) -> Option<(usize, String)> {
    if i > 0 && is_ident_byte(line.as_bytes()[i - 1]) {
        return None;
    }
    let rest = &line[i..];
    let prefix_len = ["u8R\"", "LR\"", "uR\"", "UR\"", "R\""]
        .iter()
        .find(|p| rest.starts_with(*p))
        .map(|p| p.len())?;
    let after = &rest[prefix_len..];
    let delim_end = after.find('(')?;
    let delim = &after[..delim_end];
    if delim
        .chars()
        .any(|c| c.is_whitespace() || matches!(c, ')' | '\\'))
    {
        return None;
    }
    Some((prefix_len + delim_end + 1, delim.to_string()))
}

fn python_string_prefix_len(line: &str, i: usize) -> usize {
    if i > 0 && is_ident_byte(line.as_bytes()[i - 1]) {
        return 0;
    }
    let rest = &line.as_bytes()[i..];
    let mut n = 0;
    while n < rest.len() && n < 3 {
        let b = rest[n].to_ascii_lowercase();
        if matches!(b, b'r' | b'u' | b'f' | b'b') {
            n += 1;
        } else {
            break;
        }
    }
    if n > 0 && rest.get(n).is_some_and(|b| *b == b'"' || *b == b'\'') {
        n
    } else {
        0
    }
}

fn is_char_literal_start(line: &str, i: usize) -> bool {
    let rest = &line[i + 1..];
    let mut chars = rest.chars();
    match chars.next() {
        Some('\\') => true,
        Some(_) => chars.next() == Some('\''),
        None => false,
    }
}

fn is_line_start_token(line: &str, i: usize) -> bool {
    line[..i].chars().all(char::is_whitespace)
}

fn starts_with_at(line: &str, i: usize, pat: &str) -> bool {
    line.get(i..).is_some_and(|s| s.starts_with(pat))
}

fn char_at(line: &str, i: usize) -> char {
    line[i..].chars().next().unwrap_or('\0')
}

fn char_len(line: &str, i: usize) -> usize {
    char_at(line, i).len_utf8().max(1)
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::language::Language;

    fn count(lang: Language, src: &str) -> LineStats {
        count_source(lang, src)
    }

    #[test]
    fn blank_lines_are_counted() {
        let stats = count(Language::Rust, "fn main() {}\n\n    \nlet x = 1;\n");
        assert_eq!(stats.code, 2);
        assert_eq!(stats.blank, 2);
        assert_eq!(stats.comment, 0);
    }

    #[test]
    fn single_line_comments() {
        let src = "// header\nfn main() {}\n// trailer\n";
        let stats = count(Language::Rust, src);
        assert_eq!(stats.comment, 2);
        assert_eq!(stats.code, 1);
        assert_eq!(stats.blank, 0);
    }

    #[test]
    fn python_hash_comments() {
        let src = "# comment\nx = 1  # mixed\ns = \"# not a comment\"\n\n";
        let stats = count(Language::Python, src);
        assert_eq!(stats.comment, 1);
        assert_eq!(stats.code, 2);
        assert_eq!(stats.blank, 1);
    }

    #[test]
    fn block_comments() {
        let src = "/* start\n * still comment\n */\nint x = 1;\n";
        let stats = count(Language::C, src);
        assert_eq!(stats.comment, 3);
        assert_eq!(stats.code, 1);
    }

    #[test]
    fn nested_rust_block_comments() {
        let src = "\
/* outer
/* inner */
still outer
*/
fn main() {}
";
        let stats = count(Language::Rust, src);
        assert_eq!(stats.comment, 4);
        assert_eq!(stats.code, 1);
    }

    #[test]
    fn nested_comments_do_not_apply_to_c() {
        let src = "/* outer /* inner */ int x = 1;\n";
        let stats = count(Language::C, src);
        // C ends the comment at the first `*/`, so `int x = 1;` is code.
        assert_eq!(stats.code, 1);
        assert_eq!(stats.comment, 0);
    }

    #[test]
    fn comment_markers_inside_string_literals() {
        let src = r#"
let a = "/* not a comment */";
let b = "// also not";
let c = "quote: \" // still string";
"#;
        let stats = count(Language::Rust, src);
        assert_eq!(stats.code, 3);
        assert_eq!(stats.comment, 0);
        assert_eq!(stats.blank, 1);
    }

    #[test]
    fn rust_raw_strings_hide_comment_markers() {
        let src = "let s = r#\"/* not a comment */\"#;\nlet t = r\"// nope\";\n";
        let stats = count(Language::Rust, src);
        assert_eq!(stats.code, 2);
        assert_eq!(stats.comment, 0);
    }

    #[test]
    fn mixed_code_and_comment_lines_count_as_code() {
        let src = "int x = 1; // init\nint y = 2; /* mid */ int z = 3;\n";
        let stats = count(Language::C, src);
        assert_eq!(stats.code, 2);
        assert_eq!(stats.comment, 0);
    }

    #[test]
    fn html_block_comments() {
        let src = "<!-- hidden\nstill hidden -->\n<div></div>\n";
        let stats = count(Language::Html, src);
        assert_eq!(stats.comment, 2);
        assert_eq!(stats.code, 1);
    }

    #[test]
    fn sql_dash_comments_and_strings() {
        let src = "-- note\nSELECT '-- not a comment';\n";
        let stats = count(Language::Sql, src);
        assert_eq!(stats.comment, 1);
        assert_eq!(stats.code, 1);
    }

    #[test]
    fn lua_block_comments() {
        let src = "--[[\nblock\n]]\nprint(1)\n";
        let stats = count(Language::Lua, src);
        assert_eq!(stats.comment, 3);
        assert_eq!(stats.code, 1);
    }

    #[test]
    fn empty_source_has_zero_lines() {
        let stats = count(Language::Rust, "");
        assert_eq!(stats, LineStats::default());
    }

    #[test]
    fn rust_lifetimes_are_not_char_literals() {
        let src = "fn foo<'a>(x: &'a str) { /* c */ }\n";
        let stats = count(Language::Rust, src);
        assert_eq!(stats.code, 1);
        assert_eq!(stats.comment, 0);
    }

    #[test]
    fn utf8_bom_does_not_turn_line1_comment_into_code() {
        let src = "\u{FEFF}// comment\nfn main() {}\n";
        let stats = count(Language::Rust, src);
        assert_eq!(stats.comment, 1);
        assert_eq!(stats.code, 1);
    }

    #[test]
    fn backslash_continued_strings_keep_comment_markers_inert() {
        let src = "char *s = \"hello \\\n// still string\";\nint x = 1;\n";
        let stats = count(Language::C, src);
        assert_eq!(stats.code, 3);
        assert_eq!(stats.comment, 0);
    }

    #[test]
    fn toml_multiline_strings_hide_hash_comments() {
        let src = "title = \"\"\"\n# not a comment\n\"\"\"\nname = 'x' # real\n";
        let stats = count(Language::Toml, src);
        assert_eq!(stats.code, 4);
        assert_eq!(stats.comment, 0);
    }

    #[test]
    fn yaml_and_shell_multiline_quotes_hide_hash_marks() {
        let yaml = "msg: \"hello\n# still string\"\n# comment\n";
        let yaml_stats = count(Language::Yaml, yaml);
        assert_eq!(yaml_stats.code, 2);
        assert_eq!(yaml_stats.comment, 1);

        let shell = "echo \"hello\n# still string\"\n# comment\n";
        let shell_stats = count(Language::Shell, shell);
        assert_eq!(shell_stats.code, 2);
        assert_eq!(shell_stats.comment, 1);
    }

    #[test]
    fn lua_long_strings_and_leveled_comments() {
        let src = "s = [[\n# not a comment\n]]\n--[=[\nblock\n]=]\nprint(1)\n";
        let stats = count(Language::Lua, src);
        assert_eq!(stats.code, 4);
        assert_eq!(stats.comment, 3);
    }

    #[test]
    fn crlf_line_endings_are_counted() {
        let src = "// header\r\nfn main() {}\r\n\r\n";
        let stats = count(Language::Rust, src);
        assert_eq!(stats.comment, 1);
        assert_eq!(stats.code, 1);
        assert_eq!(stats.blank, 1);
    }
}
