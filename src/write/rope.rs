//! Text that is put together from parts, without copying long ones.

use std::collections::VecDeque;

/// Text in pieces. Putting one rope into another moves the pieces, so a
/// formula that is nested deep is not copied at every level.
#[derive(Debug, Default)]
pub(super) struct Rope {
    pieces: VecDeque<Vec<u8>>,
}

impl Rope {
    /// Two pieces that are no longer than this together become one.
    const JOINED: usize = 1 << 10;
    /// The largest buffer to keep for the next text.
    const KEPT: usize = 8 << 10;

    pub(super) fn is_empty(&self) -> bool {
        self.pieces.iter().all(Vec::is_empty)
    }

    /// The last piece, to append text to.
    #[inline(always)]
    pub(super) fn tail(&mut self) -> &mut Vec<u8> {
        if self.pieces.is_empty() {
            self.pieces.push_back(Vec::new());
        }
        let last = self.pieces.len() - 1;
        &mut self.pieces[last]
    }

    pub(super) fn push(&mut self, text: &[u8]) {
        self.tail().extend_from_slice(text);
    }

    /// Moves `other` to the end. The shorter list of pieces moves, so that
    /// the work for any nesting stays small.
    pub(super) fn append(&mut self, mut other: Self) {
        if other.pieces.len() > self.pieces.len() {
            while let Some(piece) = self.pieces.pop_back() {
                other.push_front(piece);
            }
            *self = other;
        } else {
            for piece in other.pieces {
                self.push_back(piece);
            }
        }
    }

    fn push_back(&mut self, piece: Vec<u8>) {
        match self.pieces.back_mut() {
            Some(last) if last.len() + piece.len() <= Self::JOINED => {
                last.extend_from_slice(&piece)
            }
            _ => self.pieces.push_back(piece),
        }
    }

    fn push_front(&mut self, mut piece: Vec<u8>) {
        match self.pieces.front_mut() {
            Some(first) if piece.len() + first.len() <= Self::JOINED => {
                piece.extend_from_slice(first);
                *first = piece;
            }
            _ => self.pieces.push_front(piece),
        }
    }

    #[inline(always)]
    pub(super) fn pieces(&self) -> impl Iterator<Item = &[u8]> {
        self.pieces.iter().map(Vec::as_slice)
    }

    /// Drops the text, but keeps a small buffer.
    #[inline(always)]
    pub(super) fn clear(&mut self) {
        if self.pieces.len() > 1 {
            self.pieces.truncate(1);
        }
        if let Some(first) = self.pieces.front_mut() {
            first.clear();
            if first.capacity() > Self::KEPT {
                first.shrink_to(Self::KEPT);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Rope;

    fn rope(text: &str) -> Rope {
        let mut rope = Rope::default();
        rope.push(text.as_bytes());
        rope
    }

    #[test]
    fn appending_keeps_the_order() {
        let long = "x".repeat(Rope::JOINED);
        let mut inner = rope("a");
        inner.append(rope(&long));
        inner.append(rope("b"));
        let mut outer = rope("(");
        outer.append(inner);
        outer.push(b")");
        let text: Vec<u8> = outer.pieces().flatten().copied().collect();
        assert_eq!(text, format!("(a{long}b)").into_bytes());
        outer.clear();
        assert!(outer.is_empty());
    }
}
