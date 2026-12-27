//! Telegram Desktop's typing shortcuts for formatting: `**bold**`,
//! `__italic__`, `~~strike~~`, `||spoiler||`, `` `code` ``,
//! ```` ```lang\npre``` ````, `<u>underline</u>`, `> quote`, and
//! `>> collapsed quote`. Markers are removed and become entities whose
//! offsets count UTF-16 units as Telegram expects.

use grammers_client::tl;

/// Markers that wrap a span, longest first so ``` wins over `.
const MARKERS: [(&str, Kind); 6] = [
    ("```", Kind::Pre),
    ("**", Kind::Bold),
    ("__", Kind::Italic),
    ("~~", Kind::Strike),
    ("||", Kind::Spoiler),
    ("`", Kind::Code),
];

pub const QUOTE: &str = "> ";
pub const COLLAPSED_QUOTE: &str = ">> ";

pub fn quote_mark(line: &str) -> &'static str {
    [QUOTE, COLLAPSED_QUOTE]
        .into_iter()
        .find(|mark| line.starts_with(mark))
        .unwrap_or_default()
}

/// Splits a quote starting at the beginning of `text` into its mark, inner text, and remainder.
fn split_quote(text: &str) -> Option<(&'static str, String, &str)> {
    let mark = Some(quote_mark(text)).filter(|m| !m.is_empty())?;
    let lines: Vec<&str> = text
        .split('\n')
        .map_while(|line| line.strip_prefix(mark).or((line == mark.trim_end()).then_some("")))
        .collect();
    let len = lines.iter().map(|line| mark.len() + line.len() + 1).sum::<usize>() - 1;
    let quote = lines.join("\n").trim_end().to_owned();
    (!quote.is_empty()).then(|| (mark, quote, text.get(len..).unwrap_or_default()))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Bold,
    Italic,
    Underline,
    Strike,
    Spoiler,
    Code,
    Pre,
}

/// Splits `text` into the plain text to send and its formatting.
pub fn parse(text: &str) -> (String, Vec<tl::enums::MessageEntity>) {
    parse_part(text, true)
}

/// `quotes`: false inside a quote, since Telegram does not nest blockquotes.
fn parse_part(text: &str, quotes: bool) -> (String, Vec<tl::enums::MessageEntity>) {
    let mut out = String::with_capacity(text.len());
    let mut units: i32 = 0;
    let mut open: Vec<(Kind, i32, &'static str)> = Vec::new();
    let mut entities = Vec::new();
    let mut rest = text;

    while !rest.is_empty() {
        // Inside code nothing is parsed until the same marker closes it.
        if let Some(&(kind, start, marker)) = open.last() {
            if matches!(kind, Kind::Code | Kind::Pre) {
                if let Some(end) = rest.find(marker) {
                    let raw_body = &rest[..end];
                    let (language, body) = if kind == Kind::Pre && units == start {
                        split_language(raw_body)
                    } else {
                        (String::new(), raw_body)
                    };
                    out.push_str(body);
                    units += utf16_len(body);
                    open.pop();
                    if units > start {
                        entities.push(entity(kind, start, units - start, language));
                    }
                    rest = &rest[end + marker.len()..];
                    continue;
                }
                open.pop();
                let marker_units = utf16_len(marker);
                out.insert_str(byte_index(&out, start), marker);
                units += marker_units;
                for entity in &mut entities {
                    shift_after(entity, start, marker_units);
                }
                continue;
            }
        }

        let line_start = matches!(
            text[..text.len() - rest.len()].chars().next_back(),
            None | Some('\n')
        );
        if quotes && line_start && let Some((mark, quote, after)) = split_quote(rest) {
            let (quote, inner) = parse_part(&quote, false);
            let length = utf16_len(&quote);
            let collapsed = mark == COLLAPSED_QUOTE;
            entities.push(
                tl::types::MessageEntityBlockquote {
                    collapsed,
                    offset: units,
                    length,
                }
                .into(),
            );
            entities.extend(inner.into_iter().map(|mut e| {
                shift_after(&mut e, 0, units);
                e
            }));
            out.push_str(&quote);
            units += length;
            rest = after;
            continue;
        }

        // `[text](url)` hidden link.
        if rest.starts_with('[') && let Some((label, url, after)) = split_link(rest) {
            let (plain_label, inner) = parse_part(label, false);
            let length = utf16_len(&plain_label);
            if length > 0 {
                entities.push(
                    tl::types::MessageEntityTextUrl {
                        offset: units,
                        length,
                        url: url.to_owned(),
                    }
                    .into(),
                );
                entities.extend(inner.into_iter().map(|mut e| {
                    shift_after(&mut e, 0, units);
                    e
                }));
                out.push_str(&plain_label);
                units += length;
                rest = after;
                continue;
            }
        }

        // `<u>...</u>` underline tag.
        if rest.starts_with("<u>") {
            open.push((Kind::Underline, units, "<u>"));
            rest = &rest[3..];
            continue;
        }
        if rest.starts_with("</u>") {
            if let Some(index) = open.iter().rposition(|(k, _, _)| *k == Kind::Underline) {
                let inner: Vec<(Kind, i32, &'static str)> = open.drain(index + 1..).collect();
                let (_, start, _) = open.pop().expect("index is in range");
                for (_, at, marker_text) in inner.into_iter().rev() {
                    let mu = utf16_len(marker_text);
                    out.insert_str(byte_index(&out, at), marker_text);
                    units += mu;
                    for entity in &mut entities {
                        shift_after(entity, at, mu);
                    }
                }
                if units > start {
                    entities.push(entity(Kind::Underline, start, units - start, String::new()));
                }
                rest = &rest[4..];
                continue;
            }
        }

        if let Some(&(marker, kind)) = MARKERS.iter().find(|(m, _)| rest.starts_with(m)) {
            if let Some(index) = open.iter().rposition(|(k, _, _)| *k == kind) {
                let inner: Vec<(Kind, i32, &'static str)> = open.drain(index + 1..).collect();
                let (_, start, _) = open.pop().expect("index is in range");
                for (_, at, marker_text) in inner.into_iter().rev() {
                    let mu = utf16_len(marker_text);
                    out.insert_str(byte_index(&out, at), marker_text);
                    units += mu;
                    for entity in &mut entities {
                        shift_after(entity, at, mu);
                    }
                }
                if units > start {
                    entities.push(entity(kind, start, units - start, String::new()));
                }
            } else {
                open.push((kind, units, marker));
            }
            rest = &rest[marker.len()..];
            continue;
        }

        let c = rest.chars().next().expect("rest is not empty");
        out.push(c);
        units += c.len_utf16() as i32;
        rest = &rest[c.len_utf8()..];
    }

    while let Some((_, start, marker)) = open.pop() {
        let marker_units = utf16_len(marker);
        out.insert_str(byte_index(&out, start), marker);
        for entity in &mut entities {
            shift_after(entity, start, marker_units);
        }
    }
    entities.sort_by_key(offset_of);
    (out, entities)
}

fn split_link(text: &str) -> Option<(&str, &str, &str)> {
    let rest = text.strip_prefix('[')?;
    let close = rest.find(']')?;
    let label = &rest[..close];
    if label.is_empty() || label.contains('\n') {
        return None;
    }
    let after_bracket = rest.get(close + 1..)?.strip_prefix('(')?;
    let paren = after_bracket.find(')')?;
    let url = after_bracket[..paren].trim();
    if url.is_empty() || url.chars().any(char::is_whitespace) {
        return None;
    }
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("tg://")
        || lower.starts_with("mailto:")
        || lower.starts_with("www."))
    {
        return None;
    }
    Some((label, url, after_bracket.get(paren + 1..).unwrap_or_default()))
}

fn split_language(body: &str) -> (String, &str) {
    match body.split_once('\n') {
        Some((first, rest)) if !first.is_empty() && !first.contains(' ') => {
            (first.trim().to_owned(), rest)
        }
        _ => (String::new(), body),
    }
}

fn utf16_len(text: &str) -> i32 {
    text.encode_utf16().count() as i32
}

fn byte_index(text: &str, units: i32) -> usize {
    let mut count = 0;
    for (index, c) in text.char_indices() {
        if count >= units {
            return index;
        }
        count += c.len_utf16() as i32;
    }
    text.len()
}

fn entity(kind: Kind, offset: i32, length: i32, language: String) -> tl::enums::MessageEntity {
    use tl::types as t;
    match kind {
        Kind::Bold => t::MessageEntityBold { offset, length }.into(),
        Kind::Italic => t::MessageEntityItalic { offset, length }.into(),
        Kind::Underline => t::MessageEntityUnderline { offset, length }.into(),
        Kind::Strike => t::MessageEntityStrike { offset, length }.into(),
        Kind::Spoiler => t::MessageEntitySpoiler { offset, length }.into(),
        Kind::Code => t::MessageEntityCode { offset, length }.into(),
        Kind::Pre => t::MessageEntityPre {
            offset,
            length,
            language,
        }
        .into(),
    }
}

fn offset_of(entity: &tl::enums::MessageEntity) -> i32 {
    use tl::enums::MessageEntity as E;
    match entity {
        E::Bold(e) => e.offset,
        E::Italic(e) => e.offset,
        E::Underline(e) => e.offset,
        E::Strike(e) => e.offset,
        E::Spoiler(e) => e.offset,
        E::Code(e) => e.offset,
        E::Pre(e) => e.offset,
        E::Blockquote(e) => e.offset,
        E::TextUrl(e) => e.offset,
        _ => 0,
    }
}

fn shift_after(entity: &mut tl::enums::MessageEntity, at: i32, by: i32) {
    use tl::enums::MessageEntity as E;
    let offset = match entity {
        E::Bold(e) => &mut e.offset,
        E::Italic(e) => &mut e.offset,
        E::Underline(e) => &mut e.offset,
        E::Strike(e) => &mut e.offset,
        E::Spoiler(e) => &mut e.offset,
        E::Code(e) => &mut e.offset,
        E::Pre(e) => &mut e.offset,
        E::Blockquote(e) => &mut e.offset,
        E::TextUrl(e) => &mut e.offset,
        _ => return,
    };
    if *offset >= at {
        *offset += by;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans(text: &str) -> (String, Vec<(&'static str, i32, i32)>) {
        use tl::enums::MessageEntity as E;
        let (plain, entities) = parse(text);
        let list = entities
            .iter()
            .map(|entity| match entity {
                E::Bold(e) => ("bold", e.offset, e.length),
                E::Italic(e) => ("italic", e.offset, e.length),
                E::Underline(e) => ("underline", e.offset, e.length),
                E::Strike(e) => ("strike", e.offset, e.length),
                E::Spoiler(e) => ("spoiler", e.offset, e.length),
                E::Code(e) => ("code", e.offset, e.length),
                E::Pre(e) => ("pre", e.offset, e.length),
                E::Blockquote(e) => (if e.collapsed { "collapsed" } else { "quote" }, e.offset, e.length),
                _ => ("other", 0, 0),
            })
            .collect();
        (plain, list)
    }

    #[test]
    fn plain_text_is_untouched() {
        assert_eq!(spans("привет, мир"), ("привет, мир".into(), vec![]));
    }

    #[test]
    fn markers_become_entities() {
        assert_eq!(
            spans("a **b** __c__ ~~d~~ ||e|| `f` <u>g</u>"),
            (
                "a b c d e f g".into(),
                vec![
                    ("bold", 2, 1),
                    ("italic", 4, 1),
                    ("strike", 6, 1),
                    ("spoiler", 8, 1),
                    ("code", 10, 1),
                    ("underline", 12, 1),
                ]
            )
        );
    }

    #[test]
    fn offsets_count_utf16_units() {
        assert_eq!(spans("😀 **жир**"), ("😀 жир".into(), vec![("bold", 3, 3)]));
    }

    #[test]
    fn code_keeps_markers_and_language() {
        assert_eq!(spans("`**x**`"), ("**x**".into(), vec![("code", 0, 5)]));
        let (plain, entities) = parse("```rust\nfn main() {}\n```");
        assert_eq!(plain, "fn main() {}\n");
        match &entities[0] {
            tl::enums::MessageEntity::Pre(e) => {
                assert_eq!((e.offset, e.length, e.language.as_str()), (0, 13, "rust"));
            }
            other => panic!("expected Pre, got {other:?}"),
        }
    }

    #[test]
    fn quotes_take_whole_lines() {
        assert_eq!(
            spans("hi\n> 😀 **a**\n> \n> b\n>> c\nend"),
            (
                "hi\n😀 a\n\nb\nc\nend".into(),
                vec![("quote", 3, 7), ("bold", 6, 1), ("collapsed", 11, 1)]
            )
        );
        assert_eq!(spans(">> a\n>>"), ("a".into(), vec![("collapsed", 0, 1)]));
        assert_eq!(spans("2 ** 3\n> a ** b"), ("2 ** 3\na ** b".into(), vec![("quote", 7, 6)]));
        for text in ["a > b", ">_<", ">>> 1", "> "] {
            assert_eq!(spans(text), (text.into(), vec![]));
        }
        assert_eq!(spans("```\n> a```"), ("\n> a".into(), vec![("pre", 0, 4)]));
    }

    #[test]
    fn unclosed_markers_stay_literal() {
        assert_eq!(spans("2 ** 3"), ("2 ** 3".into(), vec![]));
        assert_eq!(spans("a `b"), ("a `b".into(), vec![]));
        assert_eq!(spans("<u>a"), ("<u>a".into(), vec![]));
        assert_eq!(spans("**a __b**"), ("a __b".into(), vec![("bold", 0, 5)]));
    }

    #[test]
    fn nesting_works() {
        assert_eq!(
            spans("**жирный __и курсив__**"),
            ("жирный и курсив".into(), vec![("bold", 0, 15), ("italic", 7, 8)])
        );
    }

    #[test]
    fn hidden_links_parse() {
        let (plain, entities) = parse("see [Oxigram](https://github.com/Timon2306/oxigram) now");
        assert_eq!(plain, "see Oxigram now");
        match &entities[0] {
            tl::enums::MessageEntity::TextUrl(e) => {
                assert_eq!(
                    (e.offset, e.length, e.url.as_str()),
                    (4, 7, "https://github.com/Timon2306/oxigram")
                );
            }
            other => panic!("expected TextUrl, got {other:?}"),
        }
        assert_eq!(spans("[not a link](foo bar)"), ("[not a link](foo bar)".into(), vec![]));
    }
}
