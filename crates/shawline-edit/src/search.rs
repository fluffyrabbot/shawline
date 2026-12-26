//! Bounded deterministic candidate search shared by `make_room`,
//! `place_connected`, and `feed`.

use crate::Refusal;

/// Lead wire lengths a fed source tries before an arrowhead, in order: the
/// corpus's `21 ───▶` first, then shorter, then longer.
pub(crate) const FEED_LEADS: [usize; 6] = [3, 2, 1, 4, 5, 6];

/// Candidate rows for [`crate::place_connected`]: a drop one or two rows off
/// the source's row tries level with the source first, so the wire runs
/// straight instead of jogging.
pub(crate) fn place_rows(from_row: usize, at_row: usize) -> Vec<usize> {
    if from_row != at_row && from_row.abs_diff(at_row) <= 2 {
        vec![from_row, at_row]
    } else {
        vec![at_row]
    }
}

/// Why a candidate tried by [`first_fit`] did not succeed.
pub(crate) enum Attempt {
    /// The candidate did not fit (placement or insertion failed).
    Unplaced(Option<Refusal>),
    /// The candidate fit, but wiring it in was refused.
    Unwired(Refusal),
}

/// What [`first_fit`] collected when every candidate failed.
pub(crate) struct NoFit {
    /// The first refusal from a candidate that fit but could not be wired.
    pub first_unwired: Option<Refusal>,
    /// The last refusal from a candidate that could not be placed.
    pub last_unplaced: Option<Refusal>,
}

/// Tries at most `limit` candidates from `candidates` in order and returns
/// the first `Ok(value)`. Keeps the first [`Attempt::Unwired`] refusal and
/// the last `Some` [`Attempt::Unplaced`] refusal so callers preserve their
/// refusal priority.
pub(crate) fn first_fit<C, T>(
    candidates: impl IntoIterator<Item = C>,
    limit: usize,
    mut try_one: impl FnMut(C) -> Result<T, Attempt>,
) -> Result<T, NoFit> {
    let mut first_unwired = None;
    let mut last_unplaced = None;
    for candidate in candidates.into_iter().take(limit) {
        match try_one(candidate) {
            Ok(value) => return Ok(value),
            Err(Attempt::Unwired(refusal)) => {
                first_unwired.get_or_insert(refusal);
            }
            Err(Attempt::Unplaced(refusal)) => {
                if refusal.is_some() {
                    last_unplaced = refusal;
                }
            }
        }
    }
    Err(NoFit { first_unwired, last_unplaced })
}

#[cfg(test)]
mod tests {
    use shawline_grid::Pos;

    use super::*;
    use crate::{Blockage, RefusalKind};

    fn refusal(col: usize, why: &str) -> Refusal {
        Refusal::new(Pos::new(0, col), RefusalKind::Blocked(Blockage::NoRoom), why)
    }

    #[test]
    fn first_fit_short_circuits_and_respects_limit() {
        let mut seen = Vec::new();
        let found = first_fit(0..10, 5, |c| {
            seen.push(c);
            if c == 2 { Ok(c * 10) } else { Err(Attempt::Unplaced(None)) }
        });
        assert_eq!(found.ok(), Some(20));
        assert_eq!(seen, [0, 1, 2]);

        let mut seen = Vec::new();
        let none = first_fit(0..10, 3, |c| {
            seen.push(c);
            Err::<(), _>(Attempt::Unplaced(None))
        });
        let no_fit = none.expect_err("no fit");
        assert!(no_fit.first_unwired.is_none() && no_fit.last_unplaced.is_none());
        assert_eq!(seen, [0, 1, 2]);
    }

    #[test]
    fn first_fit_keeps_first_unwired_and_last_unplaced() {
        let no_fit = first_fit(0..5, 5, |c| match c {
            0 => Err(Attempt::Unplaced(Some(refusal(0, "p0")))),
            1 => Err(Attempt::Unwired(refusal(1, "w1"))),
            2 => Err(Attempt::Unplaced(Some(refusal(2, "p2")))),
            3 => Err(Attempt::Unwired(refusal(3, "w3"))),
            _ => Err::<(), _>(Attempt::Unplaced(None)),
        })
        .expect_err("every candidate failed");
        assert_eq!(no_fit.first_unwired.unwrap().reason, "w1");
        assert_eq!(no_fit.last_unplaced.unwrap().reason, "p2");
    }

    #[test]
    fn place_rows_prefers_source_row_only_within_two_rows() {
        assert_eq!(place_rows(5, 5), [5]);
        assert_eq!(place_rows(5, 6), [5, 6]);
        assert_eq!(place_rows(5, 7), [5, 7]);
        assert_eq!(place_rows(7, 5), [7, 5]);
        assert_eq!(place_rows(5, 8), [8]);
    }
}
