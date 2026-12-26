//! Literals between quotes.

/// The lexical form of a literal, as a short string.
#[derive(Clone, Copy, Debug)]
pub(super) struct Quoted<'a>(pub(super) &'a str);

impl Quoted<'_> {
    /// What to write for each byte that a short string cannot have as it is.
    const ESCAPES: [Option<&'static [u8; 2]>; 256] = {
        let mut table = [None; 256];
        table[b'"' as usize] = Some(b"\\\"");
        table[b'\\' as usize] = Some(b"\\\\");
        table[b'\n' as usize] = Some(b"\\n");
        table[b'\r' as usize] = Some(b"\\r");
        table[b'\t' as usize] = Some(b"\\t");
        table[0x08] = Some(b"\\b");
        table[0x0c] = Some(b"\\f");
        table
    };

    /// Appends the string, and copies what needs no escape at once.
    #[inline(always)]
    pub(super) fn write(self, text: &mut Vec<u8>) {
        let mut rest = self.0.as_bytes();
        text.push(b'"');
        while let Some((at, escape)) = Self::first_escape(rest) {
            text.extend_from_slice(&rest[..at]);
            text.extend_from_slice(escape);
            rest = &rest[at + 1..];
        }
        text.extend_from_slice(rest);
        text.push(b'"');
    }

    #[inline(always)]
    fn first_escape(bytes: &[u8]) -> Option<(usize, &'static [u8; 2])> {
        const ESCAPED: [bool; 256] = {
            let mut table = [false; 256];
            let mut byte = 0;
            while byte < 256 {
                table[byte] = Quoted::ESCAPES[byte].is_some();
                byte += 1;
            }
            table
        };
        let at = bytes.iter().position(|byte| ESCAPED[usize::from(*byte)])?;
        Some((at, Self::ESCAPES[usize::from(bytes[at])]?))
    }
}
