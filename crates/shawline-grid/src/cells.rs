//! A table with a value for each cell of a sheet, where a hash map keyed
//! by cell would hash every lookup.

use crate::Pos;

/// A value for each cell, the default until set. A row is as long as its
/// last cell set, so a table is no larger than what is drawn. One as tall
/// and as wide as the sheet would be: a short text of many blank rows and
/// one very long one has more cells than fit in memory.
#[derive(Clone, Debug, Default)]
pub struct Cells<T> {
    rows: Vec<Vec<T>>,
}

impl<T: Copy + Default> Cells<T> {
    /// The value at `p`.
    pub fn get(&self, p: Pos) -> T {
        self.rows.get(p.row).and_then(|row| row.get(p.col)).copied().unwrap_or_default()
    }

    /// The value at `p`, to change.
    pub fn get_mut(&mut self, p: Pos) -> &mut T {
        if self.rows.len() <= p.row {
            self.rows.resize(p.row + 1, Vec::new());
        }
        let row = &mut self.rows[p.row];
        if row.len() <= p.col {
            row.resize(p.col + 1, T::default());
        }
        &mut row[p.col]
    }

    /// Sets the value at `p`.
    pub fn set(&mut self, p: Pos, value: T) {
        *self.get_mut(p) = value;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_reads_as_set_and_any_other_as_the_default() {
        let mut cells: Cells<u8> = Cells::default();
        cells.set(Pos::new(3, 2), 7);
        cells.set(Pos::new(1, 4), 5);
        *cells.get_mut(Pos::new(3, 2)) += 1;
        for row in 0..6 {
            for col in 0..6 {
                let want = match (row, col) {
                    (3, 2) => 8,
                    (1, 4) => 5,
                    _ => 0,
                };
                assert_eq!(cells.get(Pos::new(row, col)), want);
            }
        }
        assert_eq!(cells.get(Pos::new(usize::MAX, usize::MAX)), 0);
    }
}
