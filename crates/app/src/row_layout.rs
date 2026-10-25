//! Where each row of the wave list sits, top to bottom, now that rows can
//! have different heights (an analog row is taller than a digital one).
//! Positions are measured from the top of the first row, before scrolling.

/// The rows' positions, worked out once per frame.
#[derive(Debug, Clone, PartialEq)]
pub struct RowLayout {
    /// `tops[i]` is where row `i` starts; one extra entry at the end is
    /// where the last row ends.
    tops: Vec<f32>,
}

impl RowLayout {
    /// Rows with these heights, in order.
    pub fn new(heights: impl IntoIterator<Item = f32>) -> RowLayout {
        let mut tops = vec![0.0];
        for height in heights {
            let last = *tops.last().expect("never empty");
            tops.push(last + height);
        }
        RowLayout { tops }
    }

    pub fn len(&self) -> usize {
        self.tops.len() - 1
    }

    /// Where row `index` starts (for `index == len()`, where the list ends).
    pub fn top(&self, index: usize) -> f32 {
        self.tops[index.min(self.len())]
    }

    pub fn height(&self, index: usize) -> f32 {
        self.top(index + 1) - self.top(index)
    }

    /// The height of all rows together.
    pub fn total(&self) -> f32 {
        self.top(self.len())
    }

    /// The row at height `y`, if there is one there.
    pub fn index_at(&self, y: f32) -> Option<usize> {
        if y < 0.0 || y >= self.total() {
            return None;
        }
        // The last row starting at or above `y`.
        Some(self.tops.partition_point(|&top| top <= y) - 1)
    }

    /// Height `y` in rows: the row number plus how far down it `y` is
    /// (0 at its top, 1 at its bottom), as dragging rows uses it. Above
    /// the list it's below 0; below it, it's past the last row.
    pub fn position_at(&self, y: f32) -> f32 {
        match self.index_at(y) {
            Some(index) => index as f32 + (y - self.top(index)) / self.height(index).max(1.0),
            None if y < 0.0 => y / self.tops.get(1).map_or(1.0, |first| first.max(1.0)),
            None => self.len() as f32 + (y - self.total()).max(0.0) / 24.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_of_different_heights() {
        let layout = RowLayout::new([24.0, 72.0, 24.0]);
        assert_eq!(layout.len(), 3);
        assert_eq!((layout.top(0), layout.top(1), layout.top(2)), (0.0, 24.0, 96.0));
        assert_eq!(layout.height(1), 72.0);
        assert_eq!(layout.total(), 120.0);

        assert_eq!(layout.index_at(0.0), Some(0));
        assert_eq!(layout.index_at(23.9), Some(0));
        assert_eq!(layout.index_at(24.0), Some(1));
        assert_eq!(layout.index_at(95.0), Some(1));
        assert_eq!(layout.index_at(100.0), Some(2));
        assert_eq!(layout.index_at(120.0), None);
        assert_eq!(layout.index_at(-1.0), None);

        assert_eq!(layout.position_at(60.0), 1.5, "halfway down the tall row");
        assert_eq!(layout.position_at(132.0), 3.5, "below the list");
        assert!(layout.position_at(-12.0) < 0.0);
    }

    #[test]
    fn an_empty_list() {
        let layout = RowLayout::new([]);
        assert_eq!(layout.len(), 0);
        assert_eq!(layout.total(), 0.0);
        assert_eq!(layout.index_at(5.0), None);
        assert_eq!(layout.top(3), 0.0);
    }
}
