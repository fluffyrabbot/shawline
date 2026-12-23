//! Grid edits for Shawline Studio: every gesture becomes one checked edit to
//! the sheet's text (PLAN P6; the design is in the Shawline Studio doc).
//!
//! # Contract
//!
//! The signatures and the semantics written on them are lead-owned (P6, P7,
//! and P8's revisions and refusal kinds). The implementation behind them is
//! the edit agent's: add modules freely, but don't change what these
//! functions take, return or promise.
//!
//! Every function here takes one revision of the sheet as a [`Doc`] and
//! returns a new revision or a [`Refusal`]. The text is the only state
//! (Studio principle 1), so undo, sharing and the CLI need nothing new.
//! An edit returns the revision it checked, so whatever reads it next
//! shares that reading (PLAN P8).
//!
//! An edit is **checked**: before returning `Ok`, the result is recognized
//! again and compared with the input. It must have the same boxes (apart from
//! the one deliberately moved), the same wire connections (which ports each
//! wire joins), the same text adjacency (port names, constants, inline nodes)
//! and the same diagnostic codes. If not, the edit is refused and the sheet is
//! unchanged.

mod canon;
mod check;
mod clearing;
mod compound;
mod cut;
mod default_arm;
mod describe;
mod drawing;
mod extract;
mod inline;
mod mapped;
mod merge;
mod model;
mod mover;
mod repair;
mod restyle;
mod retext;
mod room;
mod sheet;
mod wiring;

use std::collections::HashSet;
use std::fmt;

use shawline_doc::Doc;
use shawline_grid::{Code, Dir, Grid, Pos, Rect};
use shawline_shape::{BoxShape, Diagram};
pub use shawline_shape::structure::Mapping;

use shawline_route::{BUDGET, CELL, CLEARANCE, Cell, Miss, Start, Terrain};

/// Why an edit was refused. The sheet is unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// The cell the refusal is about, for the UI to point at.
    pub at: Pos,
    /// What kind of obstacle it is, so the UI can pick a remedy. The corpus
    /// checks kinds and cells, never wording.
    pub kind: RefusalKind,
    /// A sentence the UI can show as is. It names only gestures that exist,
    /// and says what to try rather than which internal rule refused.
    pub reason: String,
    /// What would let the edit succeed, for the UI to offer. The page acts
    /// on this, never on the kind's name or the reason's words.
    pub remedy: Option<Remedy>,
}

/// What the UI can offer after a refusal (PLAN P10).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Remedy {
    /// [`make_room`] for the refused edit may succeed.
    MakeRoom,
    /// Formatting the sheet first may let the edit succeed.
    Format,
}

impl Remedy {
    /// Its name in JS: `make-room` or `format`.
    pub const fn name(self) -> &'static str {
        match self {
            Remedy::MakeRoom => "make-room",
            Remedy::Format => "format",
        }
    }
}

/// Why there is no room, which decides whether inserting room helps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Blockage {
    /// Inserting rows or columns would make room: an overlap, a parent too
    /// small, or no free path.
    NoRoom,
    /// The sheet's edge: a box can't move above row 0 or left of column 0.
    Edge,
    /// The spacing rules forbid it whatever room there is: two top-level
    /// items on one row, or text touching a stroke (SPEC §11).
    Spacing,
}

/// What stopped an edit (PLAN P8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RefusalKind {
    /// The sheet can't be read for editing: a grid error, or a text the
    /// formatter can't tidy.
    Unreadable,
    /// The cell named isn't what the edit needs: no box corner, no source,
    /// no sink, no editable wire, or a sink that already has a wire.
    Target,
    /// Studio can't make this edit: a word that isn't Shavian, or an edit
    /// whose wave hasn't landed.
    Unsupported,
    /// There is no room: the result would overlap a box, leave its parent,
    /// or find no free path. The blockage says whether inserting rows or
    /// columns may help; every blockage is named `blocked` in dumps.
    Blocked(Blockage),
    /// The router's search budget ran out before it found a path.
    GaveUp,
    /// The result would change something the edit promises to keep: the
    /// connections, the diagnostics, or its own canonical form.
    Changed,
}

impl RefusalKind {
    /// Its name in dumps and in JS: `unreadable`, `target`, `unsupported`,
    /// `blocked`, `gave-up` or `changed`.
    pub const fn name(self) -> &'static str {
        match self {
            RefusalKind::Unreadable => "unreadable",
            RefusalKind::Target => "target",
            RefusalKind::Unsupported => "unsupported",
            RefusalKind::Blocked(_) => "blocked",
            RefusalKind::GaveUp => "gave-up",
            RefusalKind::Changed => "changed",
        }
    }
}

/// The kind of refusal a router miss makes: no path means no room.
fn refusal_kind(miss: Miss) -> RefusalKind {
    match miss {
        Miss::NoPath => RefusalKind::Blocked(Blockage::NoRoom),
        Miss::GaveUp => RefusalKind::GaveUp,
    }
}

impl fmt::Display for RefusalKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl RefusalKind {
    /// The remedy a refusal of this kind offers unless its edit knows
    /// better: [`Remedy::MakeRoom`] for [`Blockage::NoRoom`].
    pub const fn remedy(self) -> Option<Remedy> {
        match self {
            RefusalKind::Blocked(Blockage::NoRoom) => Some(Remedy::MakeRoom),
            _ => None,
        }
    }
}

impl Refusal {
    /// A refusal with its kind's remedy.
    pub fn new(at: Pos, kind: RefusalKind, reason: impl Into<String>) -> Self {
        Self { at, kind, reason: reason.into(), remedy: kind.remedy() }
    }
}

/// Moves the box whose top-left corner is at `corner` by `dr` rows and `dc`
/// columns, with everything inside it.
///
/// - **Wires follow.** Each wire attached to one of the box's ports keeps its
///   far end and its author-drawn segments. Only the stretch that must change
///   is re-routed with [`route`].
/// - **Nothing else moves.** Other boxes, wires and text stay where they are.
///   Studio principle 6: authorship stays with the author.
/// - **The result is canonical.** Formatting it changes nothing, so a moved
///   drawing never needs tidying.
/// - **Refusals:** no box has its corner at `corner`, the box would overlap
///   another box or leave its parent, or a wire can't be re-routed within the
///   search budget.
pub fn move_box(doc: &Doc, corner: Pos, dr: isize, dc: isize) -> Result<Edited, Refusal> {
    let moved = mover::move_box(doc, corner, dr, dc)?;
    Ok(mapped::moved(doc, corner, dr, dc, moved))
}

/// The cheapest orthogonal path for a wire from cell `from` to cell `to`,
/// through cells that are blank in `doc` (both ends included in the path).
///
/// Cost follows the formatter's aesthetics (SPEC §11–§12): each cell costs 1,
/// each bend costs more, each crossing of an existing wire much more, and a
/// cell beside a box border or another wire costs a little extra (clearance).
/// The search is best-first with a fixed budget of expanded cells. `None`
/// when no path exists or the budget runs out, so a caller can't hang.
pub fn route(doc: &Doc, from: Pos, to: Pos) -> Option<Vec<Pos>> {
    let (grid, diagram) = (doc.grid().ok()?, doc.diagram()?);
    let sheet = Plain::new(grid, diagram, from, to);
    if sheet.cell(from) != Cell::Free || sheet.cell(to) != Cell::Free {
        return None;
    }
    if from == to {
        return Some(vec![from]);
    }
    let start = Start { pos: from, heading: None, straight: false };
    shawline_route::search(&sheet, start, &mut { BUDGET }).ok().map(|found| found.path)
}

// ---------------------------------------------------------------------------
// P7 contract: Studio Phase 1. Lead-owned and frozen; agent W implements.
//
// Endpoints are named by cell. A *source* is a node's output tee, a
// definition input's arrowhead, a constant's first cell, an arm's left
// through-port, an inline node's word (its first cell), or a switch's
// merged output, named by its first arm's right through-port at that
// ordinal. A *sink* is an arrowhead: a node input, a definition output, a
// switch selector or through-port, an arm's right through-port, or an
// inline node's input.
//
// Phase 1 refused wires at merged outputs and at inline nodes as
// unsupported. P10 wave 2 lifts both (PLAN P10, "Switch outputs" and
// "Inline nodes"):
//
// - **Merged outputs.** Connecting from an unwired merged output draws a
//   stub east from each arm's right through-port at that ordinal, joins the
//   stubs on one vertical run with tees, and routes one wire from the run
//   to the sink. Connecting from a wired one tees off its wire, as for any
//   source. The stubs and the run go with the wire's last sink, and
//   removing the wire through any of its cells removes them too.
// - **Inline nodes.** An inline node's output is a source like a node's
//   tee, and its input a sink that is always wired. An edit that would
//   leave an inline node that stays without its input wire, or without any
//   branch of its output wire, is refused as `Target`, naming the node:
//   [`remove_node`] on its word splices it out first. Re-routing never
//   touches the straight stretch through an inline node, from the line cell
//   before its arrowhead to the first cell of its output wire.
// ---------------------------------------------------------------------------

/// A callee the context palette offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// The word to write in the node box.
    pub word: String,
    pub inputs: u16,
    pub outputs: u16,
    /// What it does in plain English: a primitive's short name
    /// ([`Prim::gloss`](shawline_vm::bytecode::Prim::gloss): "add", "sub"),
    /// "empty list" for `𐑯𐑦𐑤`, the port names for a definition ("𐑯 → 𐑬").
    pub gloss: String,
    /// A primitive's mirrored partner, as its word.
    pub mirror: Option<String>,
}

/// Connects source `from` to sink `to`.
///
/// When the source has no wire yet, a new one is routed. When it has one, the
/// new branch joins that wire with a tee. The sheet's edge set becomes the
/// old one plus this pair, and nothing else changes. The result is canonical.
/// Refused when `to` already has a wire, the cells aren't a source and a sink,
/// or no route fits within the router's budget.
///
/// `from` may also be a wire's dangling end (`Y003`): that wire is extended
/// from its end to `to`, which is `Y003`'s repair (P10 wave 3).
pub fn connect(doc: &Doc, from: Pos, to: Pos) -> Result<Edited, Refusal> {
    wiring::connect(doc, from, to).map(|d| mapped::kept(doc, d))
}

/// Removes the whole wire that passes through cell `at`, with every branch.
/// Refused when no editable wire passes through `at`.
pub fn remove_wire(doc: &Doc, at: Pos) -> Result<Edited, Refusal> {
    wiring::remove_wire(doc, at).map(|d| mapped::kept(doc, d))
}

/// Removes only the branch of a wire that reaches sink `to`, back to the tee
/// it leaves from. A tee left with two arms becomes a plain stroke. When the
/// wire has no other sink, the whole wire goes, as with [`remove_wire`].
pub fn disconnect(doc: &Doc, to: Pos) -> Result<Edited, Refusal> {
    wiring::disconnect(doc, to).map(|d| mapped::kept(doc, d))
}

/// Places a canonical node box for `word` with its top-left corner at
/// `corner`: `inputs` arrowheads on its left border, `outputs` tees on its
/// right, and no wires. Refused when the box would overlap anything, or not
/// lie wholly inside one definition (or one arm of a switch).
///
/// The result names the new node's ports in its own cells, so a compound
/// gesture (place, then connect) can name them without guessing.
pub fn place_node(
    doc: &Doc,
    corner: Pos,
    word: &str,
    inputs: u16,
    outputs: u16,
) -> Result<Placed, Refusal> {
    let placed = wiring::place_node(doc, corner, word, inputs, outputs)?;
    let edited = mapped::kept(doc, placed.doc);
    Ok(Placed { doc: edited.doc, map: edited.map, tidied: edited.tidied, ..placed })
}

/// A node [`place_node`] placed.
#[derive(Debug)]
pub struct Placed {
    /// The sheet with the node in it.
    pub doc: Doc,
    /// As [`Edited::map`]: every old box and text maps; the node is new.
    pub map: Mapping,
    /// As [`Edited::tidied`].
    pub tidied: bool,
    /// The node's input arrowheads, top to bottom: sinks for [`connect`].
    pub inputs: Vec<Pos>,
    /// The node's output tees, top to bottom: sources for [`connect`].
    pub outputs: Vec<Pos>,
}

/// Removes the node box whose top-left corner is `corner`. Every wire it
/// sources goes too, and only the branches that reach its inputs
/// ([`disconnect`]).
///
/// At an inline node's word (its first cell), it splices the node out: the
/// wire into it runs straight on through the cells it held, so the node's
/// branches are fed by what fed the node.
pub fn remove_node(doc: &Doc, corner: Pos) -> Result<Edited, Refusal> {
    wiring::remove_node(doc, corner).map(|d| mapped::kept(doc, d))
}

/// What the context palette offers, in a fixed order: primitives first in
/// SPEC §9 table order (with `𐑯𐑦𐑤`), then the sheet's definitions in sheet
/// order. With `from`, a wire is being dragged from that source, so only
/// candidates with at least one input are offered.
pub fn palette(doc: &Doc, from: Option<Pos>) -> Vec<Candidate> {
    wiring::palette(doc, from)
}

// ---------------------------------------------------------------------------
// P10 contract: edits as data (PLAN P10, "Oracle first"). Lead-owned.
//
// Every gesture is one `Edit`, so Make room and repairs can hold an edit and
// replay it, and the dumps, the gates and the UI name edits the same way.
// The edits P10 adds are stubs until their wave lands: each refuses as
// `unsupported` at the cell it names.
// ---------------------------------------------------------------------------

/// One checked edit, as a value. Its `Display` is the `.studio` step syntax.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// [`move_box`].
    Move { corner: Pos, dr: isize, dc: isize },
    /// [`connect`].
    Connect { from: Pos, to: Pos },
    /// [`remove_wire`].
    RemoveWire(Pos),
    /// [`disconnect`].
    Disconnect(Pos),
    /// [`place_node`].
    PlaceNode { corner: Pos, word: String, inputs: u16, outputs: u16 },
    /// [`remove_node`].
    RemoveNode(Pos),
    /// [`rewire`].
    Rewire { from: Pos, to: Pos },
    /// [`place_connected`].
    PlaceConnected { at: Pos, word: String, inputs: u16, outputs: u16, from: Pos },
    /// [`feed`].
    Feed { to: Pos, source: NewSource },
    /// [`insert`].
    Insert(Insertion),
    /// [`delete`].
    Delete(Insertion),
    /// [`make_room`] for the edit inside.
    MakeRoom(Box<Edit>),
    /// [`set_text`].
    SetText { at: Pos, content: String },
    /// [`place_text`].
    PlaceText { at: Pos, content: String },
    /// [`remove_text`].
    RemoveText(Pos),
    /// [`place_definition`].
    PlaceDefinition { rect: Rect, name: String },
    /// [`place_switch`].
    PlaceSwitch { rect: Rect, guard: Option<String> },
    /// [`add_port`].
    AddPort { at: Pos, name: Option<String> },
    /// [`add_arm`].
    AddArm { at: Pos, guard: Option<String> },
    /// [`place_inline`].
    PlaceInline { at: Pos, word: String },
    /// [`remove_port`].
    RemovePort(Pos),
    /// [`remove_arm`].
    RemoveArm(Pos),
    /// [`remove_box`].
    RemoveBox(Pos),
    /// [`set_ports`].
    SetPorts { corner: Pos, inputs: u16, outputs: u16 },
    /// [`extract`].
    Extract { picks: Vec<Pos>, name: String },
    /// [`restyle`].
    Restyle { corner: Pos, rounded: bool },
    /// [`fix`].
    Fix(Pos),
    /// [`add_default_arm`].
    AddDefaultArm(Pos),
    /// [`tidy`].
    Tidy,
    /// [`inline`].
    Inline(Pos),
}

impl fmt::Display for Edit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let some = |f: &mut fmt::Formatter<'_>, text: &Option<String>| match text {
            Some(text) => write!(f, " {text}"),
            None => Ok(()),
        };
        match self {
            Edit::Move { corner, dr, dc } => write!(f, "move {corner} {dr} {dc}"),
            Edit::Connect { from, to } => write!(f, "connect {from} {to}"),
            Edit::RemoveWire(at) => write!(f, "remove_wire {at}"),
            Edit::Disconnect(to) => write!(f, "disconnect {to}"),
            Edit::PlaceNode { corner, word, inputs, outputs } => {
                write!(f, "place_node {corner} {word} {inputs} {outputs}")
            }
            Edit::RemoveNode(corner) => write!(f, "remove_node {corner}"),
            Edit::Rewire { from, to } => write!(f, "rewire {from} {to}"),
            Edit::PlaceConnected { at, word, inputs, outputs, from } => {
                write!(f, "place_connected {at} {word} {inputs} {outputs} {from}")
            }
            Edit::Feed { to, source } => write!(f, "feed {to} {source}"),
            Edit::Insert(i) => write!(f, "insert {i}"),
            Edit::Delete(i) => write!(f, "delete {i}"),
            Edit::MakeRoom(edit) => write!(f, "make_room {edit}"),
            Edit::SetText { at, content } => write!(f, "set_text {at} {content}"),
            Edit::PlaceText { at, content } => write!(f, "place_text {at} {content}"),
            Edit::RemoveText(at) => write!(f, "remove_text {at}"),
            Edit::PlaceDefinition { rect, name } => write!(f, "place_definition {rect} {name}"),
            Edit::PlaceSwitch { rect, guard } => {
                write!(f, "place_switch {rect}")?;
                some(f, guard)
            }
            Edit::AddPort { at, name } => {
                write!(f, "add_port {at}")?;
                some(f, name)
            }
            Edit::AddArm { at, guard } => {
                write!(f, "add_arm {at}")?;
                some(f, guard)
            }
            Edit::PlaceInline { at, word } => write!(f, "place_inline {at} {word}"),
            Edit::RemovePort(at) => write!(f, "remove_port {at}"),
            Edit::RemoveArm(at) => write!(f, "remove_arm {at}"),
            Edit::RemoveBox(corner) => write!(f, "remove_box {corner}"),
            Edit::SetPorts { corner, inputs, outputs } => write!(f, "set_ports {corner} {inputs} {outputs}"),
            Edit::Extract { picks, name } => {
                write!(f, "extract {name}")?;
                picks.iter().try_for_each(|p| write!(f, " {p}"))
            }
            Edit::Restyle { corner, rounded } => {
                write!(f, "restyle {corner} {}", if *rounded { "rounded" } else { "square" })
            }
            Edit::Fix(at) => write!(f, "fix {at}"),
            Edit::AddDefaultArm(corner) => write!(f, "add_default_arm {corner}"),
            Edit::Tidy => write!(f, "tidy"),
            Edit::Inline(at) => write!(f, "inline {at}"),
        }
    }
}

/// A checked revision and where the old sheet's parts went in it.
#[derive(Debug)]
pub struct Edited {
    pub doc: Doc,
    /// From the boxes, texts and wires of the input's canonical revision
    /// (the input itself when it is canonical) to those of `doc`. A part
    /// the edit removed maps to `None`, and so does a wire it re-routed
    /// until its edit maps wires exactly.
    pub map: Mapping,
    /// The input wasn't canonical, so the edit was made on its formatted
    /// text. The page applies that text first, as its own undo step, so
    /// that `map` starts from what it shows.
    pub tidied: bool,
}

/// Applies `edit` to `doc`.
pub fn apply(doc: &Doc, edit: &Edit) -> Result<Edited, Refusal> {
    match edit {
        Edit::Move { corner, dr, dc } => move_box(doc, *corner, *dr, *dc),
        Edit::Connect { from, to } => connect(doc, *from, *to),
        Edit::RemoveWire(at) => remove_wire(doc, *at),
        Edit::Disconnect(to) => disconnect(doc, *to),
        Edit::PlaceNode { corner, word, inputs, outputs } => place_node(doc, *corner, word, *inputs, *outputs)
            .map(|p| Edited { doc: p.doc, map: p.map, tidied: p.tidied }),
        Edit::RemoveNode(corner) => remove_node(doc, *corner),
        Edit::Rewire { from, to } => rewire(doc, *from, *to),
        Edit::PlaceConnected { at, word, inputs, outputs, from } => {
            place_connected(doc, *at, word, *inputs, *outputs, *from)
        }
        Edit::Feed { to, source } => feed(doc, *to, source),
        Edit::Insert(i) => insert(doc, *i),
        Edit::Delete(i) => delete(doc, *i),
        Edit::MakeRoom(edit) => make_room(doc, edit).map(|roomed| roomed.edited),
        Edit::SetText { at, content } => set_text(doc, *at, content),
        Edit::PlaceText { at, content } => place_text(doc, *at, content),
        Edit::RemoveText(at) => remove_text(doc, *at),
        Edit::PlaceDefinition { rect, name } => place_definition(doc, *rect, name),
        Edit::PlaceSwitch { rect, guard } => place_switch(doc, *rect, guard.as_deref()),
        Edit::AddPort { at, name } => add_port(doc, *at, name.as_deref()),
        Edit::AddArm { at, guard } => add_arm(doc, *at, guard.as_deref()),
        Edit::PlaceInline { at, word } => place_inline(doc, *at, word),
        Edit::RemovePort(at) => remove_port(doc, *at),
        Edit::RemoveArm(at) => remove_arm(doc, *at),
        Edit::RemoveBox(corner) => remove_box(doc, *corner),
        Edit::SetPorts { corner, inputs, outputs } => set_ports(doc, *corner, *inputs, *outputs),
        Edit::Extract { picks, name } => extract(doc, picks, name).map(|extracted| extracted.edited),
        Edit::Restyle { corner, rounded } => restyle(doc, *corner, *rounded),
        Edit::Fix(at) => fix(doc, *at),
        Edit::AddDefaultArm(corner) => add_default_arm(doc, *corner),
        Edit::Tidy => tidy(doc),
        Edit::Inline(at) => inline(doc, *at),
    }
}

/// Rows or columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Axis {
    Row,
    Column,
}

impl Axis {
    /// Its name in dumps and in JS: `row` or `column`.
    pub const fn name(self) -> &'static str {
        match self {
            Axis::Row => "row",
            Axis::Column => "column",
        }
    }
}

/// `count` rows or columns at cell `at`.
///
/// A row is inserted before row `at.row`, or rows `at.row..` deleted,
/// between the top and bottom borders of the top-level box that holds `at`.
/// A column is inserted before column `at.col`, or columns `at.col..`
/// deleted, across the rows of that box only, so other definitions stay
/// where they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Insertion {
    pub axis: Axis,
    pub at: Pos,
    pub count: usize,
}

impl fmt::Display for Insertion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} {}", self.axis.name(), self.at, self.count)
    }
}

/// Inserts blank rows or columns. Each inserted cell continues a stroke
/// that joins across the cut (`─`, `┄` or `│`) and is blank elsewhere. A
/// cut never splits a text: where it would fall in the gap between a text
/// and the stroke it meets, it moves to the stroke's side of the gap. The
/// result is canonical, and its structure is the old one relabelled by the
/// shift ([`Routing::Kept`](shawline_shape::structure::Routing::Kept)).
/// Refused where the top-level box doesn't hold `at`.
pub fn insert(doc: &Doc, insertion: Insertion) -> Result<Edited, Refusal> {
    cut::insert(doc, insertion)
}

/// Deletes rows or columns: [`insert`]'s exact inverse. Refused where a
/// cell to delete is neither blank nor a plain stretch of stroke.
pub fn delete(doc: &Doc, deletion: Insertion) -> Result<Edited, Refusal> {
    cut::delete(doc, deletion)
}

/// What [`make_room`] did.
#[derive(Debug)]
pub struct Roomed {
    /// The sheet with room made and the edit applied, mapped from `doc`.
    pub edited: Edited,
    /// The rows and columns it inserted, in the order it inserted them.
    pub inserted: Vec<Insertion>,
}

/// Inserts rows or columns until `edit` fits, then applies it, as one
/// checked edit. The search is deterministic and bounded; its order and
/// budget are private. Refused, with the original refusal's cell, when no
/// insertion within the budget lets `edit` succeed.
pub fn make_room(doc: &Doc, edit: &Edit) -> Result<Roomed, Refusal> {
    room::make_room(doc, edit)
}

/// Replaces the content of the text through `at` (any of its cells). A
/// constant grows or shrinks at its left end, so its wire stays put; a
/// name, title, guard or comment at its right end. The text keeps its role:
/// a constant stays a literal, a name a word, a title a `·`-word.
///
/// A node's word is renamed to any one Shavian word (P10 wave 2):
///
/// - **A node box** is redrawn at the width [`place_node`] gives the new
///   word, with its corner and every port's row kept. Wires at its right
///   border follow it as a move re-routes them.
/// - **An inline node's** word grows or shrinks at its right end, and the
///   wire after it gives way or stretches, as an input's wire does.
/// - **Ports stay** as they are, whatever the new callee takes: a different
///   arity is `C002` until [`set_ports`] matches it.
/// - **Refusals:** `Target` when `content` isn't one Shavian word;
///   `Blocked(NoRoom)` when the wider box or word would overlap anything.
///
/// At a definition port's arrowhead that has no name (`Y009`), it writes
/// `content` as the port's name, as [`add_port`] writes one (P10 wave 3):
/// the commit of the `NameField` follow-up that [`repairs`] offers.
pub fn set_text(doc: &Doc, at: Pos, content: &str) -> Result<Edited, Refusal> {
    retext::set_text(doc, at, content)
}

/// Writes a new text starting at `at`. Refused when it would meet a stroke
/// across spaces: a new constant is stray (`Y012`) until a [`connect`]
/// wires it.
pub fn place_text(doc: &Doc, at: Pos, content: &str) -> Result<Edited, Refusal> {
    retext::place_text(doc, at, content)
}

/// Removes the text through `at`: a stray text or a comment, or a constant
/// with its wire. Refused for names, titles and guards.
pub fn remove_text(doc: &Doc, at: Pos) -> Result<Edited, Refusal> {
    retext::remove_text(doc, at)
}

// ---------------------------------------------------------------------------
// P10 wave 2 contract: drawing boxes, ports and arms, and inline nodes
// (PLAN P10, "Gesture details"). Lead-owned.
//
// These edits change what the program means, so unlike the P7 edits they
// may change its diagnostics: a drawing in progress has unwired arrowheads
// and stray constants. Each is still checked. The result is canonical, and
// its structure is the input's with exactly the parts the edit names added
// or removed; every other box, text and wire maps through `Edited::map`.
// A refusal points at the cell the edit names. It is `Target` when that
// cell or a word isn't what the edit needs, and `Blocked` when there is no
// room: `NoRoom` where inserting rows or columns would help, so that
// `make_room` can retry the edit.
// ---------------------------------------------------------------------------

/// Draws an empty definition box at `rect`, rounded, titled `·name` in its
/// top border (`╭─ ·name ───╮`). `name` is one Shavian word, given without
/// its namer dot. A reserved name is drawn, and diagnosed (`Y013`).
///
/// - **Rows.** Top-level items are stacked with exactly one blank line
///   between them (SPEC §11 rule 7), never side by side. The box keeps
///   `rect`'s size and columns and goes after the items that end above
///   `rect.top`: one blank line below the last of them, or at row 0 when
///   there is none. Items below move down by whole rows to keep one blank
///   line under it. So `rect`'s rows are kept exactly when they are already
///   canonical, as they are when the build gate replays a sheet.
/// - **Refusals:** `Target` when `name` isn't one Shavian word, or `rect` is
///   too small for its title and one row inside; `Blocked(Spacing)` when
///   `rect.top` is a row of another top-level item.
pub fn place_definition(doc: &Doc, rect: Rect, name: &str) -> Result<Edited, Refusal> {
    drawing::place_definition(doc, rect, name)
}

/// Draws an empty switch box at `rect`, square, wholly inside one
/// definition or one arm, with its first arm's guard in the top border
/// (`┌─ 0 ───┐`). `None` draws a plain top border, for a first arm that is
/// the default. Until it has a selector or a divider, recognition reads it
/// as a node with no word (`Y002`, and `Y016` with a guard).
///
/// Refused as `Target` when `guard` isn't a constant (a number, a «text»
/// or `𐑯𐑦𐑤`) or `rect` is too small for it and one row inside, and as
/// `Blocked(NoRoom)` when the box would overlap anything or leave its
/// definition or arm.
pub fn place_switch(doc: &Doc, rect: Rect, guard: Option<&str>) -> Result<Edited, Refusal> {
    drawing::place_switch(doc, rect, guard)
}

/// Adds a port at border cell `at`, which must be plain border: not a
/// corner, a port, a title or guard, or a divider's end. The port has no
/// wire, so an arrowhead is unwired (`Y019`) until a [`connect`].
///
/// - **A definition's** left border takes an input, `▶ name` with the name
///   inside; its right border takes an output, `▶ name` with the name
///   outside. `name` is one Shavian word, and a definition's port needs
///   one.
/// - **A switch's** top border takes its one selector, `▼`. Its left border
///   takes a through-port into the arm whose rows hold `at`, and its right
///   border one out of it, both `▶`. The square box [`place_switch`] draws
///   takes them before it reads as a switch. They take no name.
/// - **A node's** left or right border: [`set_ports`] with one more input
///   or output. `at` only picks the side, and the port takes no name.
/// - **Refusals:** `Target` for a cell that can't take a port, or a `name`
///   that doesn't fit the port; `Blocked(NoRoom)` when the cells the
///   arrowhead or the name need aren't clear.
pub fn add_port(doc: &Doc, at: Pos, name: Option<&str>) -> Result<Edited, Refusal> {
    drawing::add_port(doc, at, name)
}

/// Removes the port at border cell `at`, [`add_port`]'s inverse, with its
/// wires:
///
/// - a definition's input with its name and every wire it sources, or an
///   output with its name and the branch reaching it ([`disconnect`]). An
///   input no wire inside uses also leaves every call of its definition
///   whose ports match it, with the branch reaching it and a constant that
///   fed only that branch, so the calls keep matching (`W002`'s repair);
/// - a selector with the branch reaching it;
/// - a through-port with its wires on both sides: the branch reaching it,
///   and the wire it starts. A right through-port's outer wire is its stub
///   of a merged output: the merge loses that stub, and goes with its last;
/// - a node's port: [`set_ports`] with one fewer on that side, except that
///   it is `at`'s port that goes, with its wire, and the others keep theirs.
///
/// Refused as `Target` when no port is at `at`.
pub fn remove_port(doc: &Doc, at: Pos) -> Result<Edited, Refusal> {
    clearing::remove_port(doc, at)
}

/// Draws a switch divider across the row of left-border cell `at`
/// (`├┄┄┄┤`, or `├┄ guard ┄┄┤`), splitting the arm that holds that row: the
/// rows below the divider become a new arm, guarded by `guard` (`None` for
/// the default arm). Through-ports keep their rows, so each goes with the
/// arm that now holds it. The box is a switch, or the square box
/// [`place_switch`] draws.
///
/// Refused as `Target` when `at` isn't such a left-border cell or `guard`
/// isn't a constant, and as `Blocked(NoRoom)` when the row isn't blank
/// inside the box or either arm would be left with no row.
pub fn add_arm(doc: &Doc, at: Pos, guard: Option<&str>) -> Result<Edited, Refusal> {
    drawing::add_arm(doc, at, guard)
}

/// Removes the divider through `at` (any of its cells) and the arm below
/// it, [`add_arm`]'s inverse: the divider's guard, everything inside the
/// arm, and the arm's through-ports with their wires, as [`remove_port`]
/// removes them. The arm's rows stay, blank, in the arm above. Refused as
/// `Target` when no divider runs through `at`.
pub fn remove_arm(doc: &Doc, at: Pos) -> Result<Edited, Refusal> {
    clearing::remove_arm(doc, at)
}

/// Removes the box whose top-left corner is `corner` with everything inside
/// it, the inverse of [`place_definition`] and [`place_switch`]:
///
/// - **a node:** [`remove_node`];
/// - **a switch:** everything in its arms, its ports with their wires as
///   [`remove_port`] removes them, and the box;
/// - **a definition:** everything inside it, its title, its outputs' names
///   and the box. The top-level items below it move up by whole rows, so
///   one blank line still separates them. Calls of it stay, and are
///   diagnosed (`C001`).
///
/// Refused as `Target` when no box has its corner at `corner`.
pub fn remove_box(doc: &Doc, corner: Pos) -> Result<Edited, Refusal> {
    clearing::remove_box(doc, corner)
}

/// Gives the node box whose top-left corner is `corner` `inputs` inputs and
/// `outputs` outputs, redrawn as [`place_node`] draws it with the corner
/// kept. Port `i` on each side keeps its wire for every `i` below the new
/// count, re-routed as a move re-routes it; a port past the new count goes,
/// with its wire, as [`remove_port`] removes it. This is `C002`'s repair.
///
/// Refused as `Target` when no node box has its corner at `corner` (a
/// switch, a definition or an inline node) or the counts are more than a
/// node box can hold, and as `Blocked(NoRoom)` when the taller box would
/// overlap anything or leave its parent.
pub fn set_ports(doc: &Doc, corner: Pos, inputs: u16, outputs: u16) -> Result<Edited, Refusal> {
    clearing::set_ports(doc, corner, inputs, outputs)
}

/// Splices a 1→1 call of `word` into the straight horizontal stretch of
/// wire through `at`, as `─▶ word ─`, its word starting at `at` and its
/// arrowhead two cells before. Every cell from the line cell before the
/// arrowhead to the cell after the word's trailing space must be a plain
/// `─` of one wire: no tee, bend, crossing or port. The wire's stretch up
/// to the arrowhead stays the node's input wire, and the rest becomes its
/// output wire, so every sink keeps its source. Whatever `word` names, the
/// node is 1→1: a callee of another arity is diagnosed (`C002`).
///
/// Refused as `Target` when no horizontal wire runs through `at` or `word`
/// isn't one Shavian word, and as `Blocked(NoRoom)` when the straight
/// stretch is too short.
pub fn place_inline(doc: &Doc, at: Pos, word: &str) -> Result<Edited, Refusal> {
    inline::place_inline(doc, at, word)
}

// ---------------------------------------------------------------------------
// P10 wave 3 contract: extracting a definition, restyling a box, fixing
// slips, a default arm, and repairs (PLAN P10, "Extracting a definition"
// and "Repairs"). Lead-owned. Until the wave lands, the edits refuse as
// `unsupported` and `repairs` offers nothing.
// ---------------------------------------------------------------------------

/// The names a new port takes, in order: the letters typed by one key each,
/// in the keys' alphabetical order (a, b, k, d, e, f, g, h, i, j, l, m, n,
/// o, p, r, s, t, u, v, w, y, z). [`extract`] and Studio's Box tool both
/// name ports with the first one the definition doesn't have yet.
pub const PORT_NAMES: [char; 23] = [
    '𐑨', '𐑚', '𐑒', '𐑛', '𐑧', '𐑓', '𐑜', '𐑣', '𐑦', '𐑡', '𐑤', '𐑥', '𐑯', '𐑪', '𐑐', '𐑮', '𐑕', '𐑑', '𐑳', '𐑝',
    '𐑢', '𐑘', '𐑟',
];

/// What [`extract`] made.
#[derive(Debug)]
pub struct Extracted {
    /// The sheet with the new definition and the call to it. Its map sends
    /// each picked box and text to its place inside the new definition.
    pub edited: Edited,
    /// The new definition's top-left corner.
    pub definition: Pos,
    /// The call node's top-left corner.
    pub call: Pos,
}

/// Moves the parts `picks` names into a new definition titled `·name`, and
/// calls it where they were, as one checked edit (PLAN P10, "Extracting a
/// definition"):
///
/// - **The pick.** Each cell names a node box or a switch by its corner, an
///   inline node by its word's first cell, or a constant by its first cell,
///   all in one scope. A switch is picked whole, with everything in it.
/// - **The definition** goes one blank line below the sheet's last
///   top-level item, at column 0, as [`place_definition`] places one. The
///   picked parts keep their placement relative to one another, and so do
///   the wires among them.
/// - **Ports.** Each wire into the pick becomes an input, one per source
///   outside it, and each wire out of it an output, one per source inside
///   it. Both are ordered row-major by the wire's first cell.
/// - **Names.** An input takes the name of the definition input its wire
///   comes from. Every other port takes the first of [`PORT_NAMES`] that
///   the new definition doesn't have yet.
/// - **The call** is a node for `name` with its corner at the pick's
///   top-left corner and the definition's ports. A single node's wires are
///   re-routed the way a move re-routes them; a pick of several parts is
///   cleared, and the call's wires are routed afresh.
/// - **Checked:** the result is canonical and has the input's codes. The
///   edit doesn't run the program; the gate checks that its output stays.
/// - **Refusals:** `Target` when a cell names none of those parts, the
///   parts lie in two scopes, or `name` isn't two or more Shavian letters
///   that no definition has; `Blocked(NoRoom)` when the call doesn't fit
///   where the pick was; `Changed` when the codes would change.
pub fn extract(doc: &Doc, picks: &[Pos], name: &str) -> Result<Extracted, Refusal> {
    extract::extract(doc, picks, name)
}

/// Redraws the corners of the box whose top-left corner is `corner`,
/// rounded (`╭╮╰╯`) or square (`┌┐└┘`), and nothing else. The repair for
/// `Y014`, `Y015` and `Y018`: its structure is the input's, and its codes
/// may change. Refused as `Target` when no box has its corner at `corner`.
pub fn restyle(doc: &Doc, corner: Pos, rounded: bool) -> Result<Edited, Refusal> {
    restyle::restyle(doc, corner, rounded)
}

/// Moves every slipped border cell home, as `shawline fmt --fix` does
/// ([`Doc::fixed`]), as one edit: the repair for `S012`. `at` names the
/// slip the repair is offered for, where a refusal points. Its map sends
/// each slipped cell's box to the box made whole. Refused as `Target` when
/// the sheet has no slip.
pub fn fix(doc: &Doc, at: Pos) -> Result<Edited, Refusal> {
    restyle::fix(doc, at)
}

/// Adds a default arm below the last arm of the switch whose top-left
/// corner is `corner`: the repair for `W001`.
///
/// - Rows are inserted above the switch's bottom border, as [`insert`]
///   inserts them, for a divider and the arm's rows.
/// - The arm has a right through-port at each of the switch's result
///   ordinals, each joined from outside to that ordinal's merge, so the
///   arms still have equal results (`Y011`).
/// - Inside, each port's arrowhead is unwired (`Y019`) until the author
///   wires the arm's value, which the repair's follow-up starts.
///
/// Refused as `Target` when `corner` isn't a switch's corner or the switch
/// already has a default arm, and as `Blocked(NoRoom)` when a merge can't
/// take the new stub.
pub fn add_default_arm(doc: &Doc, corner: Pos) -> Result<Edited, Refusal> {
    default_arm::add_default_arm(doc, corner)
}

/// A known fix for one diagnostic (PLAN P10, "Repairs").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repair {
    /// The diagnostic's cell.
    pub at: Pos,
    /// The diagnostic's code.
    pub code: Code,
    /// What the fix does, as a button says it. It starts "Fix…" when the
    /// fix has a follow-up, since it isn't one click.
    pub label: String,
    /// The edit that makes the fix, or `None` when the follow-up is all
    /// of it.
    pub edit: Option<Edit>,
    /// What the page does after `edit`.
    pub then: Followup,
}

/// What a repair leaves to the author after its edit. Its cell is on the
/// sheet the repair's `edit` leaves, or on the input when `edit` is `None`:
/// `W001`'s new through-port exists only after its edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Followup {
    None,
    /// Open the inspector's name field on the text or port at this cell.
    NameField(Pos),
    /// Start a connection at this arrowhead or source, as `W` does.
    DrawWire(Pos),
}

impl Followup {
    /// Its name in dumps and in JS: `none`, `name_field` or `draw_wire`.
    pub const fn name(self) -> &'static str {
        match self {
            Followup::None => "none",
            Followup::NameField(_) => "name_field",
            Followup::DrawWire(_) => "draw_wire",
        }
    }
}

/// The repairs `doc`'s diagnostics have, in diagnostic order, at most one
/// per diagnostic. Each repair's edit is tried, and the repair is offered
/// only when the edit clears its diagnostic and adds no error but those its
/// follow-up resolves, so a Fix button never leads to a refusal. The table
/// (PLAN P10, "Repairs"):
///
/// | Code | Repair | Edit, follow-up |
/// |---|---|---|
/// | `S012` | Move the slipped cell home | [`Edit::Fix`] |
/// | `Y003` | Connect the end to the nearest free arrowhead in its scope; when there is none, remove the wire, with the constant that feeds it if one does. The label says which | `Connect`, `RemoveWire` or `RemoveText` |
/// | `Y004` | Remove the dangling wire, with the constant that feeds it if one does | `RemoveWire` or `RemoveText` |
/// | `Y009`, `Y013`, `C004` | Name it: the field's commit is a [`set_text`] | `NameField` |
/// | `Y012` | Wire a literal when an unwired arrowhead in its scope can take it, and otherwise remove the stray text | `DrawWire`, or `RemoveText` |
/// | `Y019` | Wire it, starting from the arrowhead | `DrawWire` |
/// | `Y001` | Add the namer dot | `SetText` |
/// | `Y014`, `Y018` | Square or round its corners, as its place asks | `Restyle` |
/// | `Y015` | Make its corners agree, as its place asks | `Restyle` |
/// | `C001` | "Did you mean …?": the known name at edit distance 1, offered only when exactly one is | `SetText` |
/// | `C002` | Match the callee's ports; Fix…, wiring the first new input, when an input is added | `SetPorts`, then `DrawWire` when it adds an arrowhead |
/// | `C005` | Add `·𐑥𐑱𐑯` below the sheet | `PlaceDefinition` |
/// | `C006` | Remove main's inputs | `RemovePort`, the first; the next repair offers the next |
/// | `W001` | Fix…: add a default arm, then wire its value | [`Edit::AddDefaultArm`], then `DrawWire` |
/// | `W002` | Remove the unused input | `RemovePort` |
///
/// Every other code has no known fix in Phase 2. A repair that has an
/// `edit` clears its diagnostic when applied and adds no error code, except
/// those its follow-up resolves (`Y019` for `DrawWire`).
pub fn repairs(doc: &Doc) -> Vec<Repair> {
    repair::repairs(doc)
}

impl Edit {
    /// The cell the edit names first, where a refusal about it points.
    pub fn at(&self) -> Pos {
        match self {
            Edit::Move { corner: at, .. }
            | Edit::Connect { to: at, .. }
            | Edit::RemoveWire(at)
            | Edit::Disconnect(at)
            | Edit::PlaceNode { corner: at, .. }
            | Edit::RemoveNode(at)
            | Edit::Rewire { to: at, .. }
            | Edit::PlaceConnected { at, .. }
            | Edit::Feed { to: at, .. }
            | Edit::SetText { at, .. }
            | Edit::PlaceText { at, .. }
            | Edit::RemoveText(at)
            | Edit::AddPort { at, .. }
            | Edit::AddArm { at, .. }
            | Edit::PlaceInline { at, .. }
            | Edit::RemovePort(at)
            | Edit::RemoveArm(at)
            | Edit::RemoveBox(at)
            | Edit::SetPorts { corner: at, .. }
            | Edit::Restyle { corner: at, .. }
            | Edit::Fix(at)
            | Edit::AddDefaultArm(at)
            | Edit::Inline(at) => *at,
            Edit::Tidy => Pos::new(0, 0),
            Edit::Extract { picks, .. } => picks.first().copied().unwrap_or(Pos::new(0, 0)),
            Edit::Insert(i) | Edit::Delete(i) => i.at,
            Edit::MakeRoom(edit) => edit.at(),
            Edit::PlaceDefinition { rect, .. } | Edit::PlaceSwitch { rect, .. } => {
                Pos::new(rect.top, rect.left)
            }
        }
    }
}

/// Moves the branch reaching sink `to` off its source and onto source
/// `from`, as one edit: [`disconnect`] then [`connect`], refused whole when
/// either is.
pub fn rewire(doc: &Doc, from: Pos, to: Pos) -> Result<Edited, Refusal> {
    compound::rewire(doc, from, to)
}

/// The palette's gesture after a wire from source `from` is dropped on
/// blank cell `at`: places a node for `word` near `at` (its first input on
/// `at`'s row, the corner offset and retried as the page does today) and
/// connects `from` to its first input, as one edit. Refused whole when no
/// placement can be wired.
pub fn place_connected(
    doc: &Doc,
    at: Pos,
    word: &str,
    inputs: u16,
    outputs: u16,
    from: Pos,
) -> Result<Edited, Refusal> {
    compound::place_connected(doc, at, word, inputs, outputs, from)
}

/// A source [`feed`] places.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NewSource {
    /// A constant, as written: a number, a `«»` text, or `𐑯𐑦𐑤`.
    Constant(String),
    /// A node for `word`, fed from its first output.
    Node { word: String, inputs: u16, outputs: u16 },
}

impl fmt::Display for NewSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NewSource::Constant(content) => write!(f, "constant {content}"),
            NewSource::Node { word, inputs, outputs } => write!(f, "node {word} {inputs} {outputs}"),
        }
    }
}

/// The palette's gesture after a drag from the unwired arrowhead `to` is
/// dropped on blank sheet, or the arrowhead is picked and a source chosen:
/// places `source` and wires it into `to`, as one checked edit. A constant
/// goes on `to`'s row, left of the arrowhead, as `21 ───▶`; a node goes
/// left of it with its first output on that row, the corner offset and
/// retried as [`place_connected`] does. Refused whole when no placement can
/// be wired; the intermediate sheet, where a constant would meet the
/// arrowhead unwired, is never returned.
pub fn feed(doc: &Doc, to: Pos, source: &NewSource) -> Result<Edited, Refusal> {
    compound::feed(doc, to, source)
}

/// What a box is, by how recognition reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BoxKind {
    /// A top-level box.
    Definition,
    /// A box inside a definition with dividers or a selector on its top
    /// edge.
    Switch,
    /// Any other box inside a definition: a call.
    Node,
}

impl BoxKind {
    /// Its name in JS: `definition`, `switch` or `node`.
    pub const fn name(self) -> &'static str {
        match self {
            BoxKind::Definition => "definition",
            BoxKind::Switch => "switch",
            BoxKind::Node => "node",
        }
    }
}

/// The editing kind of a recognized box, including on a half-built sheet.
pub fn box_kind(shape: &BoxShape) -> BoxKind {
    if shape.parent.is_none() {
        BoxKind::Definition
    } else if !shape.dividers.is_empty() || shape.ports.iter().any(|p| p.side == Dir::N) {
        BoxKind::Switch
    } else {
        BoxKind::Node
    }
}

/// The cells [`disconnect`] would clear for sink `to`, in the text as
/// given, row-major. Empty when it would be refused.
pub fn branch(doc: &Doc, to: Pos) -> Vec<Pos> {
    // The cells that change, read off the result on the canonical sheet
    // the edit drew on, then carried back to the text as given by their
    // place in the box around them.
    let Ok(cut) = disconnect(doc, to) else { return Vec::new() };
    let Ok(sheets) = canon::Sheets::read(doc, to) else { return Vec::new() };
    let (before, _) = sheets.canon();
    let Ok(after) = cut.doc.grid() else { return Vec::new() };
    let mut cells = Vec::new();
    for row in 0..before.height() {
        for col in 0..before.width() {
            let p = Pos::new(row, col);
            if before.get(p) != ' ' && after.get(p) != before.get(p) {
                cells.extend(sheets.shown(p));
            }
        }
    }
    cells.sort();
    cells
}

/// What hover, the inspector, the palette and the drawing's hover title say
/// about a word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Description {
    /// The described cells' first cell.
    pub at: Pos,
    /// How many cells are described.
    pub width: usize,
    /// Markdown: a call word or definition title is described; with
    /// `gloss`, a line follows with the word's reading and the keys that
    /// type it, and a primitive's short name.
    pub text: String,
}

/// The description of the word covering `at`, or `None` when there is
/// nothing to say. Call words and definition titles are described. With
/// `gloss`, every Shavian word (ports, text and comments too) also gets a
/// line with its reading and the keys that type it, and a primitive its
/// short name on that line.
pub fn describe(doc: &Doc, at: Pos, gloss: bool) -> Option<Description> {
    describe::describe(doc, at, gloss)
}

// ---------------------------------------------------------------------------
// Studio helpers beyond the P7 contract, for the playground's drag gesture.
// They read the sheet exactly as the contract's edits do.

/// A cell where a wire can start or end, for the UI to hit-test and
/// highlight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    /// The cell naming it, as [`connect`] takes it.
    pub at: Pos,
    /// Sources and sinks connect only within one scope: equal keys.
    pub scope: (usize, usize),
    /// A wire already meets it. A wired sink takes no other; a wired
    /// source fans out.
    pub wired: bool,
    /// How many cells from `at` eastward name it too: a constant's whole
    /// text, or an input's arrowhead through its name.
    pub span: usize,
}

/// Every source and every sink of `doc`, each in row-major order. Empty
/// when the text has grid errors.
pub fn endpoints(doc: &Doc) -> (Vec<Endpoint>, Vec<Endpoint>) {
    let (Ok(grid), Some(diagram)) = (doc.grid(), doc.diagram()) else {
        return (Vec::new(), Vec::new());
    };
    let model = model::Model::new(grid, diagram);
    let (sources, sinks) = model.endpoints();
    let sources = sources
        .into_iter()
        .map(|(at, s, wired)| {
            let span = s.goal.col.saturating_sub(at.col).max(1);
            Endpoint { at, scope: s.scope, wired, span }
        })
        .collect();
    let sinks = sinks
        .into_iter()
        .map(|(s, wired)| Endpoint { at: s.at, scope: s.scope, wired, span: 1 })
        .collect();
    (sources, sinks)
}

/// Where a dragged wire is anchored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    /// Dragged out of a source, towards a sink or blank sheet.
    Source(Pos),
    /// Dragged back out of an unwired sink's arrowhead, towards a source or
    /// blank sheet.
    Sink(Pos),
}

/// A live preview of a dragged wire. Nothing is edited.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    /// The whole polyline [`connect`] would draw, ends included: from the
    /// source's own cell (a port, or the last cell of the text a wire
    /// starts from, such as an input's name) or the tee where it joins the
    /// source's wire, to the sink or to the blank cell the drag is over.
    pub path: Vec<Pos>,
    /// The path starts on the source's existing wire, at a new tee.
    pub joins_wire: bool,
}

/// What [`connect`] would draw for a drag anchored at `anchor` and
/// released at `to`: a free endpoint of the other kind in the same scope,
/// or a blank cell. `None` when nothing fits.
pub fn preview(doc: &Doc, anchor: Anchor, to: Pos) -> Option<Preview> {
    wiring::preview(doc, anchor, to)
}

/// For each wire of the recognized diagram (`Diagram::wires` order), the
/// cell naming its source as [`connect`] takes it, when the wire is
/// editable: so a drag may start on a wire to fan it out.
pub fn wire_sources(doc: &Doc) -> Vec<Option<Pos>> {
    wiring::wire_sources(doc)
}

/// A sheet as [`route`] sees it: blank cells are free except where a new
/// stroke would touch an existing wire end, port or text gap, straight
/// wire lines may be crossed, and box borders (title gaps included) wall
/// regions off.
struct Plain<'a> {
    grid: &'a Grid,
    diagram: &'a Diagram,
    walls: HashSet<Pos>,
    /// The ends may sit where a wire meets a port.
    ends: [Pos; 2],
}

impl<'a> Plain<'a> {
    fn new(grid: &'a Grid, diagram: &'a Diagram, from: Pos, to: Pos) -> Self {
        let mut walls = sheet::borders(diagram);
        walls.extend(sheet::keep_clear(grid, diagram, |_, _| false).into_iter().map(|(_, p)| p));
        Self { grid, diagram, walls, ends: [from, to] }
    }

    fn stroke(&self, p: Pos) -> bool {
        self.diagram.strokes.get(p).is_some()
    }
}

impl Terrain for Plain<'_> {
    fn cell(&self, p: Pos) -> Cell {
        if p.row >= self.grid.height()
            || p.col >= self.grid.width()
            || (self.walls.contains(&p) && !self.ends.contains(&p))
        {
            return Cell::Blocked;
        }
        match self.grid.get(p) {
            ' ' => Cell::Free,
            '─' | '-' => Cell::Line(true),
            '│' | '|' => Cell::Line(false),
            _ => Cell::Blocked,
        }
    }

    fn extra(&self, p: Pos) -> u32 {
        let near =
            Dir::ALL.into_iter().filter_map(|d| p.step(d)).filter(|&q| self.stroke(q)).count();
        near as u32 * CLEARANCE
    }

    fn goal(&self, p: Pos, _heading: Dir) -> Option<u32> {
        (p == self.ends[1]).then(|| CELL + self.extra(p))
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_forgiving;
#[cfg(test)]
mod tests_drawing;
#[cfg(test)]
mod tests_repair;

/// Draws the whole sheet afresh by automatic layout
/// ([`shawline_layout::relayout`]), as one edit: Studio's Tidy, and
/// `shawline fmt --relayout`.
///
/// - **The program stays.** The same wiring, port order and evaluation
///   order, and every word, comment and definition keeps its text and order.
///   Nothing of the old placement stays: it is the one edit that moves the
///   author's work, and only on request.
/// - **The result is canonical** and has no errors. It may have lints the
///   input hadn't, when a dense program doesn't fit their thresholds.
/// - **Refusals:** `Unreadable` when the sheet has errors, `Unsupported`
///   when it is larger than the layout's limits, `Changed` when no drawing
///   passed the layout's checks.
pub fn tidy(doc: &Doc) -> Result<Edited, Refusal> {
    let text = shawline_layout::relayout(doc).map_err(laid_out)?;
    Ok(redrawn(doc, text))
}

/// Replaces the call whose box or word holds `at` with the body of the
/// definition it calls, the inverse of [`extract`], as one edit
/// ([`shawline_layout::inline`]):
///
/// - **The body** takes the call's place: each wire into the call now feeds
///   what the body's input fed, and whatever read the call's outputs reads
///   what fed the body's outputs. The body's nodes run where the call ran,
///   in the body's own order.
/// - **The caller is laid out afresh,** since the body rarely fits where
///   the call was. Every other definition keeps its drawing.
/// - **The definition goes** when nothing calls it any more and it isn't
///   `·𐑥𐑱𐑯`, so inlining what was just extracted gives the sheet back.
/// - **Refusals:** `Unreadable` when the sheet has errors, `Target` when
///   `at` holds no call of a definition on the sheet, `Unsupported` when the
///   caller would be larger than the layout's limits or another definition
///   shares the lines Inline replaces, `Changed` when no drawing passed the
///   layout's checks. Comments go with the nodes they describe.
pub fn inline(doc: &Doc, at: Pos) -> Result<Edited, Refusal> {
    // The layout reads the canonical sheet, so `at` is carried over to it
    // by what it names. A cell that names nothing carries over as one that
    // holds nothing, which the layout refuses. A sheet with errors is
    // refused by the layout, with its own words.
    let text = if doc.has_errors() {
        shawline_layout::inline(doc, at)
    } else {
        let sheets = canon::Sheets::read(doc, at)?;
        let cell = sheets.entity(at).or_else(|| sheets.place(at)).unwrap_or(Pos::new(usize::MAX, usize::MAX));
        shawline_layout::inline(sheets.doc(), cell)
    };
    let text = text.map_err(|r| Refusal { at, ..laid_out(r) })?;
    Ok(redrawn(doc, text))
}

/// A layout refusal in the edit contract's terms.
fn laid_out(r: shawline_layout::Refusal) -> Refusal {
    use shawline_layout::RefusalKind as L;
    let kind = match r.kind {
        L::Invalid => RefusalKind::Unreadable,
        L::Target => RefusalKind::Target,
        L::TooLarge | L::Unsupported => RefusalKind::Unsupported,
        L::Failed => RefusalKind::Changed,
    };
    Refusal::new(Pos::new(0, 0), kind, r.reason)
}

/// A revision drawn afresh: parts are found again only by what they join,
/// since nothing keeps its place.
fn redrawn(doc: &Doc, text: String) -> Edited {
    let new = Doc::new(text);
    let map = mapped::map(mapped::before(doc), mapped::read(&new), |_| None);
    Edited { doc: new, map, tidied: mapped::tidied(doc) }
}
