//! Text that is put together from parts, without copying long ones.

use std::collections::VecDeque;

/// Text in pieces. Putting one rope into another moves the pieces, so a
/// formula that is nested deep is not copied at every level.
#[derive(Debug, Default)]
pub(super) struct Rope {
    pieces: VecDeque<String>,
}

impl Rope {
    /// Two pieces that are no longer than this together become one.
    const JOINED: usize = 1 << 10;
    /// The largest buffer to keep for the next text.
    const KEPT: usize = 8 << 10;

    pub(super) fn is_empty(&self) -> bool {
        self.pieces.iter().all(String::is_empty)
    }

    pub(super) fn push_str(&mut self, text: &str) {
        match self.pieces.back_mut() {
            Some(last) => last.push_str(text),
            None => self.pieces.push_back(text.to_owned()),
        }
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

    fn push_back(&mut self, piece: String) {
        match self.pieces.back_mut() {
            Some(last) if last.len() + piece.len() <= Self::JOINED => last.push_str(&piece),
            _ => self.pieces.push_back(piece),
        }
    }

    fn push_front(&mut self, mut piece: String) {
        match self.pieces.front_mut() {
            Some(first) if piece.len() + first.len() <= Self::JOINED => {
                piece.push_str(first);
                *first = piece;
            }
            _ => self.pieces.push_front(piece),
        }
    }

    pub(super) fn pieces(&self) -> impl Iterator<Item = &str> {
        self.pieces.iter().map(String::as_str)
    }

    /// Drops the text, but keeps a small buffer.
    pub(super) fn clear(&mut self) {
        self.pieces.truncate(1);
        if let Some(first) = self.pieces.front_mut() {
            first.clear();
            first.shrink_to(Self::KEPT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Rope;

    fn rope(text: &str) -> Rope {
        let mut rope = Rope::default();
        rope.push_str(text);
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
        outer.push_str(")");
        let text: String = outer.pieces().collect();
        assert_eq!(text, format!("(a{long}b)"));
        outer.clear();
        assert!(outer.is_empty());
    }
}
