//! Retain the source text that produced each offset. The command-line
//! drivers opt into this mapping; single-buffer clients keep local offsets.
use super::{Preprocessor, Source, Word};
use crate::{Diagnostic, Result};
use alloc::{rc::Rc, string::String, vec::Vec};

struct Line {
    at: usize,
    number: usize,
    name: Rc<str>,
}
struct File {
    base: usize,
    source: String,
    lines: Vec<Line>,
}

/// Source text and #line directives for one or more translation units.
/// Includes have independent spans even when the same header is included
/// multiple times with different line control directives.
#[derive(Default)]
pub struct SourceMap {
    files: Vec<File>,
}
impl SourceMap {
    pub(super) fn add(&mut self, path: &str, source: String, mark: usize) -> Result<Source> {
        // Separate EOF from the next file's first byte.
        let base = self.files.last().map_or(0, |f| f.base + f.source.len() + 1);
        self.files.push(File {
            base,
            source,
            lines: alloc::vec![Line {
                at: base,
                number: 1,
                name: path.into()
            }],
        });
        let file = self.files.last().unwrap();
        let mut parsed = Source::new(&file.source, path, mark, None).map_err(|mut e| {
            e.offset += base;
            e
        })?;
        parsed.text.base = base;
        Ok(parsed)
    }
    pub(super) fn set_line(&mut self, at: usize, number: usize, name: Option<&[u8]>) {
        let idx = self.files.partition_point(|f| f.base <= at) - 1;
        let file = &mut self.files[idx];
        let name = name.map_or_else(
            || file.lines.last().unwrap().name.clone(),
            |s| Rc::from(String::from_utf8_lossy(s).as_ref()),
        );
        file.lines.push(Line { at, number, name });
    }
    /// Process a translation unit without copying the input bytes.
    pub fn process(
        &mut self,
        pp: &mut Preprocessor,
        source: String,
        path: &str,
    ) -> Result<Vec<Word>> {
        let first = self.add(path, source, 0)?;
        pp.process_source(first, path, Some(self))
    }
    /// Resolve a diagnostic to the presumed filename, source row and
    /// column, including after returning from nested headers.
    pub fn render(&self, d: &Diagnostic, kind: &str) -> String {
        let Some(idx) = self
            .files
            .partition_point(|f| f.base <= d.offset)
            .checked_sub(1)
        else {
            return d.message.clone();
        };
        let file = &self.files[idx];
        let index = file.lines.partition_point(|l| l.at <= d.offset) - 1;
        let line = &file.lines[index];
        d.render_at(
            &line.name,
            &file.source[line.at - file.base..],
            kind,
            d.offset - line.at,
            line.number,
        )
    }
}
