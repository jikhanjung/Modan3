//! Lines of text files from any program.

/// Numbered lines (from 1) without a byte order mark, ended by LF, CR LF or, as on
/// classic Mac OS, CR alone.
pub(crate) fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let end = if text.contains('\n') { '\n' } else { '\r' };
    text.trim_start_matches('\u{feff}')
        .split_terminator(end)
        .enumerate()
        .map(|(i, line)| (i + 1, line.trim_end_matches('\r')))
}
