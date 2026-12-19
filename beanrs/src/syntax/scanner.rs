//! A cursor over source text with small, context-free reading steps.

use super::diagnostic::{Code, Diagnostic};
use super::Span;

/// A parse failure inside one directive.
pub(crate) type Fail = Box<Diagnostic>;

/// Result of a reading step.
pub(crate) type Step<T> = Result<T, Fail>;

pub(crate) fn fail<T>(code: Code, message: impl Into<String>, span: Span) -> Step<T> {
    Err(Box::new(Diagnostic::new(code, message, span)))
}

#[derive(Debug, Clone)]
pub(crate) struct Scanner<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> Scanner<'a> {
    pub(crate) fn new(src: &'a str) -> Self {
        Self { src, pos: 0 }
    }

    pub(crate) fn src(&self) -> &'a str {
        self.src
    }

    pub(crate) fn pos(&self) -> usize {
        self.pos
    }

    pub(crate) fn set_pos(&mut self, pos: usize) {
        self.pos = pos;
    }

    pub(crate) fn eof(&self) -> bool {
        self.pos >= self.src.len()
    }

    pub(crate) fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    pub(crate) fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    pub(crate) fn peek_second(&self) -> Option<char> {
        self.rest().chars().nth(1)
    }

    pub(crate) fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    pub(crate) fn eat(&mut self, c: char) -> bool {
        let hit = self.peek() == Some(c);
        if hit {
            self.pos += c.len_utf8();
        }
        hit
    }

    pub(crate) fn take_while(&mut self, keep: impl Fn(char) -> bool) -> &'a str {
        let start = self.pos;
        let len = self
            .rest()
            .find(|c: char| !keep(c))
            .unwrap_or(self.rest().len());
        self.pos += len;
        &self.src[start..self.pos]
    }

    /// Skips spaces and tabs; tells whether any were skipped.
    pub(crate) fn skip_blanks(&mut self) -> bool {
        !self.take_while(|c| c == ' ' || c == '\t').is_empty()
    }

    /// At the end of the meaningful part of a line: line break, comment or end of text.
    pub(crate) fn at_line_end(&self) -> bool {
        matches!(self.peek(), None | Some('\n' | '\r' | ';'))
    }

    /// Offset of the end of the current line, before its line break.
    pub(crate) fn line_end(&self) -> usize {
        let end = self
            .rest()
            .find('\n')
            .map_or(self.src.len(), |i| self.pos + i);
        let line = &self.src[..end];
        line.strip_suffix('\r').map_or(end, str::len)
    }

    /// Moves past the line break of the current line.
    pub(crate) fn next_line(&mut self) {
        self.pos = self
            .rest()
            .find('\n')
            .map_or(self.src.len(), |i| self.pos + i + 1);
    }

    /// Reads an optional `;` comment, then requires the end of the line and
    /// moves to the next line.
    pub(crate) fn finish_line(&mut self) -> Step<Option<String>> {
        self.skip_blanks();
        let comment = (self.peek() == Some(';')).then(|| {
            let end = self.line_end();
            let text = self.src[self.pos..end].trim_end().to_owned();
            self.pos = end;
            text
        });
        self.expect_line_break()?;
        Ok(comment)
    }

    fn expect_line_break(&mut self) -> Step<()> {
        self.eat('\r');
        if self.eof() || self.eat('\n') {
            return Ok(());
        }
        let span = Span::new(self.pos, self.line_end());
        fail(Code::UnexpectedToken, "expected the end of the line", span)
    }

    /// The text of the current line from the cursor, without the line break.
    pub(crate) fn rest_of_line(&self) -> &'a str {
        &self.src[self.pos..self.line_end()]
    }

    /// A span from `start` to the cursor.
    pub(crate) fn span_from(&self, start: usize) -> Span {
        Span::new(start, self.pos)
    }

    /// A span over the next character, or an empty span at the end.
    pub(crate) fn here(&self) -> Span {
        let len = self.peek().map_or(0, char::len_utf8);
        Span::new(self.pos, self.pos + len)
    }
}
