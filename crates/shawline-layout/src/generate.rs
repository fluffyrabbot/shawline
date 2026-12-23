//! A seeded generator of random typed programs, for checking the layout on
//! sheets nobody drew.
//!
//! Lead-owned contract: the signatures and promises here.
//!
//! [`sheet`] returns a syntax tree, not a drawing: its geometry is made up,
//! and only the order it gives is meaningful (node words, and so evaluation
//! order; definitions in their order). Every sheet it returns:
//!
//! - lowers with `shawline_ir::lower` to a program and no errors (warnings
//!   such as `W001` are allowed);
//! - is typed: no instruction can fail with `R004`, whatever arm runs;
//! - terminates: definitions call only definitions later in the sheet, so
//!   there is no recursion, and `·𐑥𐑱𐑯` is the first definition;
//! - uses every kind of node the language has: boxed calls of primitives and
//!   of the sheet's definitions, inline nodes, number, text and `𐑯𐑦𐑤`
//!   constants, a boxed `𐑯𐑦𐑤`, fan-out, unused outputs, and switches with
//!   guards, a default arm or none, through-ports and several results,
//!   nested to the size's depth;
//! - may fail at run time (`R001`–`R003`, `R005`, `R006`), often at more than
//!   one node, which is what checks that a layout keeps evaluation order.
//!
//! The same seed and size always give the same sheet.

use shawline_syntax::ast::Sheet;

/// How large a generated sheet is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    /// Definitions, `·𐑥𐑱𐑯` included. At least 1.
    pub definitions: usize,
    /// The most nodes in one scope, constants and inline nodes included.
    pub nodes: usize,
    /// How deeply switches nest. 0 means no switches.
    pub depth: usize,
}

impl Size {
    /// A typical sheet: what a person draws in Studio.
    pub const SMALL: Size = Size { definitions: 2, nodes: 8, depth: 1 };
    /// Larger than any corpus sheet.
    pub const LARGE: Size = Size { definitions: 4, nodes: 20, depth: 2 };
}

/// The sheet for `seed` at `size` (module docs).
pub fn sheet(seed: u64, size: Size) -> Sheet {
    let _ = (seed, size);
    todo!("checker: sheet")
}
