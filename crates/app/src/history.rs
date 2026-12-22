//! Undo and redo for the wave view's list of rows.
//!
//! Nothing that edits the list has to know about undo. Once per frame the
//! list is compared with how it was; if it differs, the old version is
//! kept. So every edit can be undone: adding, removing, moving, renaming,
//! radix, colour, groups.
//!
//! Versions are kept as layout rows, which name signals by path, so
//! undo still works after a re-run has reloaded the waveform.

use crate::layout::RowLayout;

/// How many steps back are kept.
const MAX_STEPS: usize = 100;

type Rows = Vec<RowLayout>;

#[derive(Debug, Default)]
pub struct History {
    /// The list as last seen.
    current: Rows,
    /// Earlier versions, the latest last.
    undo: Vec<Rows>,
    /// Versions undone, the latest last.
    redo: Vec<Rows>,
}

impl History {
    /// Forgets everything, e.g. when another waveform is opened.
    pub fn clear(&mut self) {
        *self = History::default();
    }

    /// Takes `rows` as the starting point without making an undo step
    /// (a layout was restored; the user didn't edit anything).
    pub fn start_from(&mut self, rows: Rows) {
        self.current = rows;
    }

    /// Notes an edit if `rows` differs from last time.
    pub fn track(&mut self, rows: Rows) {
        if rows == self.current {
            return;
        }
        self.undo.push(std::mem::replace(&mut self.current, rows));
        self.redo.clear();
        if self.undo.len() > MAX_STEPS {
            self.undo.remove(0);
        }
    }

    /// The rows to go back to, or `None` if there's nothing to undo.
    pub fn undo(&mut self) -> Option<&Rows> {
        let earlier = self.undo.pop()?;
        self.redo.push(std::mem::replace(&mut self.current, earlier));
        Some(&self.current)
    }

    /// The rows to go forward to, or `None` if there's nothing to redo.
    pub fn redo(&mut self) -> Option<&Rows> {
        let later = self.redo.pop()?;
        self.undo.push(std::mem::replace(&mut self.current, later));
        Some(&self.current)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(labels: &[&str]) -> Rows {
        labels.iter().map(|label| RowLayout::Divider { label: label.to_string() }).collect()
    }

    #[test]
    fn steps_back_and_forward() {
        let mut history = History::default();
        history.start_from(rows(&["a"]));
        assert!(!history.can_undo(), "restoring a layout isn't an edit");
        history.track(rows(&["a", "b"]));
        history.track(rows(&["a", "b"])); // nothing changed: no step
        history.track(rows(&["b"]));
        assert_eq!(history.undo(), Some(&rows(&["a", "b"])));
        assert_eq!(history.undo(), Some(&rows(&["a"])));
        assert_eq!(history.undo(), None);
        assert_eq!(history.redo(), Some(&rows(&["a", "b"])));
        // A new edit drops what could have been redone.
        history.track(rows(&["c"]));
        assert!(!history.can_redo());
        assert_eq!(history.undo(), Some(&rows(&["a", "b"])));
    }

    #[test]
    fn keeps_a_limited_number_of_steps() {
        let mut history = History::default();
        for n in 0..MAX_STEPS + 20 {
            history.track(rows(&[&n.to_string()]));
        }
        assert_eq!(history.undo.len(), MAX_STEPS);
    }
}
