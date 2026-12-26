//! The wire router: a best-first search over grid cells, costed by the
//! formatter's aesthetics (SPEC §11–§12). Studio's edits and automatic
//! layout share it, so a wire drawn either way follows the same preferences.
//!
//! The search is generic over a [`Terrain`], which says what each cell is
//! and where the route may end. Studio's route gesture runs it over a plain
//! sheet; its move gesture runs it with goals on the wire it is reconnecting.

use std::cmp::Reverse;
use std::collections::hash_map::Entry;
use std::collections::{BinaryHeap, HashMap};
use std::hash::{BuildHasherDefault, Hasher};

use shawline_grid::{Dir, Pos};

/// Every cost is in half cells, so clearance can cost less than a cell.
///
/// Each cell a wire takes.
pub const CELL: u32 = 2;
/// Each bend: three cells, so a straight run wins over a short jog.
pub const BEND: u32 = 6;
/// Each crossing of an existing wire: thirty cells. SPEC §12 lints more
/// than two crossings in a definition, so a detour is nearly always better.
pub const CROSS: u32 = 60;
/// Each neighbouring stroke (a box border or another wire): half a cell.
pub const CLEARANCE: u32 = 1;
/// A new fan-out point on an existing wire.
pub const TEE: u32 = 4;
/// Where a new fan-out point goes on a source's wire, in cells from the
/// source: two strokes in, as the corpus draws fan-out (`──┬───▶` over
/// `└───▶`).
pub const TEE_AT: u32 = 2;
/// Each cell a new fan-out point lies from [`TEE_AT`]: a cell and a half,
/// more than a branch's own cell costs, so a branch leaves its wire as near
/// the source as open ground allows, and its straight run is long enough
/// for inline nodes.
pub const LATE: u32 = 3;
/// Most search states one edit expands before giving up, over all its
/// searches. A sheet's interior is a few thousand cells, four headings
/// each, so this is several sheets' worth.
pub const BUDGET: usize = 40_000;

/// What a cell means to a new wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// Open ground.
    Free,
    /// A cell the route can't enter.
    Blocked,
    /// A straight wire line the route may cross at right angles; `true`
    /// when the line is horizontal.
    Line(bool),
}

/// The ground a search runs over.
pub trait Terrain {
    /// What `p` is. Anything outside the search area is [`Cell::Blocked`].
    fn cell(&self, p: Pos) -> Cell;

    /// Extra cost for taking free cell `p`, such as clearance.
    fn extra(&self, p: Pos) -> u32;

    /// The cost of ending the route by stepping into `p` while heading
    /// `heading`, or `None` if the route can't end there.
    fn goal(&self, p: Pos, heading: Dir) -> Option<u32>;

    /// Extra cost for bending at `p`.
    fn bend_extra(&self, _p: Pos) -> u32 {
        0
    }
}

/// Where a search starts.
#[derive(Clone, Copy, Debug)]
pub struct Start {
    /// The cell the route starts from.
    pub pos: Pos,
    /// The direction the route is already travelling, if any.
    pub heading: Option<Dir>,
    /// The first step must continue `heading`, as out of a port.
    pub straight: bool,
}

/// Why a search found no route.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Miss {
    /// Every reachable state was tried: no route exists.
    NoPath,
    /// The budget ran out first: a route may exist.
    GaveUp,
}

/// A route the search found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// From the start to the goal, both included.
    pub path: Vec<Pos>,
    /// What the route cost, in half cells.
    pub cost: u32,
}

struct Node {
    pos: Pos,
    heading: Option<Dir>,
    /// The next step must go straight on: out of a port, or through a crossing.
    straight: bool,
    parent: Option<usize>,
    /// What the route to here cost.
    cost: u32,
    /// The route ends here.
    goal: bool,
}

/// A search state in one word, which hashes in one step: its cell, the
/// heading it was entered by (or none) and whether the next step must go
/// straight on. A state's cell is on the sheet, whose rows and columns
/// number far fewer than 2^30 each (a row that long wouldn't fit in
/// memory), so no two states share a word.
fn key(pos: Pos, heading: Option<Dir>, straight: bool) -> u64 {
    const LIMIT: usize = 1 << 30;
    assert!(pos.row < LIMIT && pos.col < LIMIT, "a route's cells are on the sheet");
    let heading = heading.map_or(4, |d| d as u64);
    ((pos.row as u64) << 34) | ((pos.col as u64) << 4) | (heading << 1) | u64::from(straight)
}

/// Hashes a [`key`] by one multiply, as rustc's FxHash does. std's hash
/// resists keys chosen to collide, which costs more than the lookups here
/// do. This one's order never varies, so it would hide code that depends on
/// a map's order: look its map up, never iterate it.
#[derive(Default)]
struct KeyHasher(u64);

impl Hasher for KeyHasher {
    fn write_u64(&mut self, key: u64) {
        // The product's best bits are its high ones, and the table indexes
        // by the low ones.
        self.0 = key.wrapping_mul(0xf135_7aea_2e62_a9c5).rotate_left(26);
    }

    fn write(&mut self, _: &[u8]) {
        unreachable!("a key is one u64");
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

/// The cheapest route from `start` to a goal of `terrain`. Each state
/// expanded takes one from `budget`, which an edit shares between all its
/// searches. Ties go to the route found first, so the result is
/// deterministic.
pub fn search(
    terrain: &impl Terrain,
    start: Start,
    budget: &mut usize,
) -> Result<Found, Miss> {
    explore(terrain, start, budget, &|_| 0, Order::Cost, u32::MAX, true)
}

/// The route [`search`] finds to a goal of `terrain` reached by stepping
/// into `target`, found with far less work when `target` is far away.
///
/// The search runs twice. First it heads for `target` (A\*, with
/// [`estimate`] as the remaining cost) to learn the cheapest route's cost.
/// Then it runs exactly as [`search`] does, but never queues a state whose
/// cost so far plus its estimate passes that cost. The estimate never
/// exceeds the cost left and grows by at most a step's cost per step, so
/// no state on any cheapest route is left out, and the states kept are
/// taken in [`search`]'s order: the route is the one [`search`] returns,
/// ties included.
///
/// `terrain`'s goals must all be the single cell `target`, and every step
/// into another cell must cost at least [`CELL`], as [`Cell::Free`] and
/// [`Cell::Line`] do.
///
/// Where [`search`] would find a route within `budget`, this finds the
/// same one and charges no more. Where it would find none, nor does this,
/// at the same charge. Where it would give up, this gives up too, or finds
/// the route [`search`] would with more budget. The first pass isn't
/// charged, so the work of both together can reach twice `budget`.
pub fn search_toward(
    terrain: &impl Terrain,
    start: Start,
    target: Pos,
    budget: &mut usize,
) -> Result<Found, Miss> {
    two_pass(terrain, start, budget, &|p| estimate(p, target))
}

/// States the first search of [`search_toward`] may take that [`search`]
/// need not: those costing as much as the route, at `target` or beside it,
/// where the estimate is 0. Five cells, at most eight states each.
const MARGIN: usize = 40;

/// [`search_toward`] with the estimate `h`.
fn two_pass(terrain: &impl Terrain, start: Start, budget: &mut usize, h: &dyn Fn(Pos) -> u32) -> Result<Found, Miss> {
    // The first search takes only states [`search`] takes before its
    // goal, and at most `MARGIN` others.
    let allowed = budget.saturating_add(MARGIN);
    let mut left = allowed;
    let best = match explore(terrain, start, &mut left, h, Order::Estimate, u32::MAX, false) {
        Ok(best) => best,
        Err(miss) => {
            // With no route, both take every state reachable, once each.
            let spent = allowed - left;
            return Err(if miss == Miss::NoPath && spent <= *budget {
                *budget -= spent;
                Miss::NoPath
            } else {
                *budget = 0;
                Miss::GaveUp
            });
        }
    };
    explore(terrain, start, budget, h, Order::Cost, best.cost, true)
}

/// A lower bound on the cost from `p` to a route ending by a step into
/// `target`: every step but the last takes a cell, which costs at least
/// [`CELL`], and the last costs at least nothing.
pub fn estimate(p: Pos, target: Pos) -> u32 {
    let steps = p.row.abs_diff(target.row) + p.col.abs_diff(target.col);
    CELL.saturating_mul(u32::try_from(steps.saturating_sub(1)).unwrap_or(u32::MAX))
}

/// Which states a search takes first.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Order {
    /// The cheapest so far: Dijkstra's order, which [`search`] promises.
    Cost,
    /// The cheapest so far plus the estimate: A\*.
    Estimate,
}

/// The search behind [`search`] and [`search_toward`]: states taken in
/// `order`, ties to the one queued first, and no state queued whose cost
/// plus `h` passes `bound`.
fn explore(
    terrain: &impl Terrain,
    start: Start,
    budget: &mut usize,
    h: &dyn Fn(Pos) -> u32,
    order: Order,
    bound: u32,
    need_path: bool,
) -> Result<Found, Miss> {
    // A\* breaks ties toward the goal, so it doesn't spread across ground
    // where many routes cost the same. Both parts in one word, the first
    // above the second.
    let rank = |cost: u32, hq: u32| -> u64 {
        let (first, second) = match order {
            Order::Cost => (cost, 0),
            Order::Estimate => (cost.saturating_add(hq), hq),
        };
        (u64::from(first) << 32) | u64::from(second)
    };
    let mut nodes = vec![Node {
        pos: start.pos,
        heading: start.heading,
        straight: start.straight,
        parent: None,
        cost: 0,
        goal: false,
    }];
    let mut best: HashMap<u64, u32, BuildHasherDefault<KeyHasher>> = HashMap::default();
    best.insert(key(start.pos, start.heading, start.straight), 0);
    // (rank, node): nodes are numbered in the order they are queued, so
    // ties go to the one queued first.
    let mut heap = BinaryHeap::new();
    let start_h = if order == Order::Estimate { h(start.pos) } else { 0 };
    heap.push(Reverse((rank(0, start_h), 0usize)));

    while let Some(Reverse((_, id))) = heap.pop() {
        let cost = nodes[id].cost;
        if nodes[id].goal {
            let path = if need_path {
                let mut path = Vec::new();
                let mut at = Some(id);
                while let Some(i) = at {
                    path.push(nodes[i].pos);
                    at = nodes[i].parent;
                }
                path.reverse();
                path
            } else {
                Vec::new()
            };
            return Ok(Found { path, cost });
        }
        let (pos, heading, straight) = (nodes[id].pos, nodes[id].heading, nodes[id].straight);
        if best.get(&key(pos, heading, straight)).is_some_and(|&b| b < cost) {
            continue;
        }
        if *budget == 0 {
            return Err(Miss::GaveUp);
        }
        *budget -= 1;
        for d in Dir::ALL {
            if let Some(h) = heading
                && (d == h.opposite() || (straight && d != h))
            {
                continue;
            }
            let Some(q) = pos.step(d) else { continue };
            let bend = match heading {
                Some(h) if h != d => BEND + terrain.bend_extra(pos),
                _ => 0,
            };
            if let Some(join) = terrain.goal(q, d) {
                let total = cost + bend + join;
                if total > bound {
                    continue;
                }
                let hq = if order == Order::Estimate { h(q) } else { 0 };
                heap.push(Reverse((rank(total, hq), nodes.len())));
                nodes.push(Node { pos: q, heading: Some(d), straight: false, parent: Some(id), cost: total, goal: true });
                continue;
            }
            let (step, through) = match terrain.cell(q) {
                Cell::Free => (CELL + terrain.extra(q), false),
                Cell::Line(horizontal) if horizontal != d.is_horizontal() => (CROSS, true),
                _ => continue,
            };
            let next = cost + bend + step;
            let hq = h(q);
            // Left out before it can mark the state as reached, so the
            // states kept are queued exactly as without a bound.
            if next.saturating_add(hq) > bound {
                continue;
            }
            match best.entry(key(q, Some(d), through)) {
                Entry::Occupied(mut e) => {
                    if *e.get() <= next {
                        continue;
                    }
                    e.insert(next);
                }
                Entry::Vacant(e) => {
                    e.insert(next);
                }
            }
            heap.push(Reverse((rank(next, hq), nodes.len())));
            nodes.push(Node { pos: q, heading: Some(d), straight: through, parent: Some(id), cost: next, goal: false });
        }
    }
    Err(Miss::NoPath)
}

/// The direction from `a` to its neighbour `b`.
pub fn toward(a: Pos, b: Pos) -> Dir {
    match (b.row.cmp(&a.row), b.col.cmp(&a.col)) {
        (std::cmp::Ordering::Less, _) => Dir::N,
        (std::cmp::Ordering::Greater, _) => Dir::S,
        (_, std::cmp::Ordering::Greater) => Dir::E,
        _ => Dir::W,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A field drawn as text: `.` free, `#` blocked, `-` and `|` crossable
    /// lines, `G` the goal.
    struct Field {
        rows: Vec<Vec<char>>,
    }

    impl Field {
        fn new(art: &str) -> Self {
            Self { rows: art.lines().map(|l| l.chars().collect()).collect() }
        }

        fn at(&self, p: Pos) -> char {
            self.rows.get(p.row).and_then(|r| r.get(p.col)).copied().unwrap_or('#')
        }
    }

    impl Terrain for Field {
        fn cell(&self, p: Pos) -> Cell {
            match self.at(p) {
                '.' => Cell::Free,
                '-' => Cell::Line(true),
                '|' => Cell::Line(false),
                _ => Cell::Blocked,
            }
        }

        fn extra(&self, _p: Pos) -> u32 {
            0
        }

        fn goal(&self, p: Pos, _heading: Dir) -> Option<u32> {
            (self.at(p) == 'G').then_some(CELL)
        }
    }

    fn from(row: usize, col: usize) -> Start {
        Start { pos: Pos::new(row, col), heading: None, straight: false }
    }

    #[test]
    fn crosses_when_the_detour_is_long() {
        let field = Field::new("#|##\n.|.G\n#|##\n");
        let found = search(&field, from(1, 0), &mut { BUDGET }).unwrap();
        assert_eq!(found.path, [Pos::new(1, 0), Pos::new(1, 1), Pos::new(1, 2), Pos::new(1, 3)]);
        assert_eq!(found.cost, CROSS + 2 * CELL);
    }

    #[test]
    fn no_bend_inside_a_crossing() {
        // Turning down inside the line would be a four-way junction.
        let field = Field::new(".|.\n#.#\n#G#\n");
        assert_eq!(search(&field, from(0, 0), &mut { BUDGET }), Err(Miss::NoPath));
    }

    #[test]
    fn searches_share_one_budget() {
        // Crossing a ten-cell corridor expands ten states.
        let field = Field::new("..........G\n");
        let mut budget = 15;
        assert!(search(&field, from(0, 0), &mut budget).is_ok());
        assert_eq!(budget, 5);
        assert_eq!(search(&field, from(0, 0), &mut budget), Err(Miss::GaveUp));
        // A walled-in start runs out of states, not budget.
        assert_eq!(search(&Field::new(".#G\n"), from(0, 0), &mut { BUDGET }), Err(Miss::NoPath));
    }

    /// A field of `rows` by `cols` from `seed`: mostly open, with walls
    /// and crossable lines, and the goal somewhere.
    fn random_field(seed: u64, rows: usize, cols: usize) -> (Field, Pos) {
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let mut art: Vec<Vec<char>> = (0..rows)
            .map(|_| {
                (0..cols)
                    .map(|_| match next() % 20 {
                        0..=2 => '#',
                        3 => '-',
                        4 => '|',
                        _ => '.',
                    })
                    .collect()
            })
            .collect();
        let goal = Pos::new(next() as usize % rows, next() as usize % cols);
        art[goal.row][goal.col] = 'G';
        art[0][0] = '.';
        let text: String = art.into_iter().map(|r| r.into_iter().collect::<String>() + "\n").collect();
        (Field::new(&text), goal)
    }

    /// Starts in every corner of a field, free or straight out of a port.
    fn starts(rows: usize, cols: usize) -> Vec<Start> {
        let corners = [Pos::new(0, 0), Pos::new(0, cols - 1), Pos::new(rows - 1, 0), Pos::new(rows - 1, cols - 1)];
        corners
            .into_iter()
            .flat_map(|pos| {
                [Start { pos, heading: None, straight: false }]
                    .into_iter()
                    .chain(Dir::ALL.into_iter().map(move |d| Start { pos, heading: Some(d), straight: true }))
            })
            .collect()
    }

    /// Plain and two-pass searches from every start on `fields` random
    /// fields, with the estimate `h`: how many disagree, on route or cost.
    fn disagreements(fields: u64, h: &dyn Fn(Pos, Pos) -> u32) -> usize {
        let mut differ = 0;
        for seed in 0..fields {
            let (field, goal) = random_field(seed, 9, 14);
            for start in starts(9, 14) {
                let plain = search(&field, start, &mut { BUDGET });
                let toward = two_pass(&field, start, &mut { BUDGET }, &|p| h(p, goal));
                if plain != toward {
                    differ += 1;
                }
            }
        }
        differ
    }

    /// The goal cell of a field.
    fn goal_of(field: &Field) -> Pos {
        (0..field.rows.len())
            .flat_map(|r| (0..field.rows[r].len()).map(move |c| Pos::new(r, c)))
            .find(|&p| field.at(p) == 'G')
            .expect("a goal")
    }

    #[test]
    fn searching_toward_the_goal_takes_the_plain_route() {
        // Ground where routes tie, so only the order in which states are
        // taken decides between them: open ground, where a bend may go in
        // any column; two equal ways round a block from the top-left
        // corner. Then ground without ties: a walled room, a line to
        // cross, a goal reached from behind.
        let fields = [
            "......\n......\n......\n.....G\n",
            "...\n.#.\n..G\n",
            "..........\n.########.\n.#..G...#.\n.#......#.\n.###..###.\n..........\n",
            "...|...\n...|...\n...|..G\n...|...\n",
            "G.....\n####..\n......\n",
        ];
        for art in fields {
            let field = Field::new(art);
            let (rows, cols) = (field.rows.len(), field.rows[0].len());
            for start in starts(rows, cols) {
                let (mut plain_left, mut left) = (BUDGET, BUDGET);
                let plain = search(&field, start, &mut plain_left);
                assert_eq!(search_toward(&field, start, goal_of(&field), &mut left), plain, "{start:?} on\n{art}");
                assert!(left >= plain_left, "spent more from {start:?} on\n{art}");
            }
        }
        assert_eq!(disagreements(300, &estimate), 0);
    }

    #[test]
    fn searching_toward_the_goal_finds_no_route_where_there_is_none() {
        let field = Field::new("..#...\n..#.G.\n..#...\n");
        let (mut plain_left, mut left) = (BUDGET, BUDGET);
        assert_eq!(search(&field, from(0, 0), &mut plain_left), Err(Miss::NoPath));
        assert_eq!(search_toward(&field, from(0, 0), Pos::new(1, 4), &mut left), Err(Miss::NoPath));
        assert_eq!(left, plain_left);
        // With too little budget to see that, both give up.
        let (mut plain_left, mut left) = (3, 3);
        assert_eq!(search(&field, from(0, 0), &mut plain_left), Err(Miss::GaveUp));
        assert_eq!(search_toward(&field, from(0, 0), Pos::new(1, 4), &mut left), Err(Miss::GaveUp));
    }

    #[test]
    fn an_estimate_too_high_is_caught() {
        // Four times the bound leaves out states on the cheapest routes.
        assert!(disagreements(300, &|p, goal| 4 * estimate(p, goal)) > 0);
    }

    #[test]
    fn searching_toward_the_goal_takes_less_work() {
        // Forty cells along the middle row of open ground: the plain search
        // spreads in every direction, the estimate keeps to the row.
        let mut rows = vec![".".repeat(60); 30];
        rows[15].replace_range(10..11, "G");
        let field = Field::new(&(rows.join("\n") + "\n"));
        let start = Start { pos: Pos::new(15, 50), heading: None, straight: false };
        let goal = Pos::new(15, 10);
        let (mut plain, mut toward, mut first) = (BUDGET, BUDGET, BUDGET);
        let route = search(&field, start, &mut plain).unwrap();
        assert_eq!(search_toward(&field, start, goal, &mut toward).unwrap(), route);
        // Both passes count, though only the second is charged.
        explore(&field, start, &mut first, &|p| estimate(p, goal), Order::Estimate, u32::MAX, false).unwrap();
        let (plain, both) = (BUDGET - plain, 2 * BUDGET - toward - first);
        assert!(both < plain / 2, "{both} against {plain}");
    }

    #[test]
    fn straight_start_goes_straight_first() {
        let field = Field::new("...\n...\n..G\n");
        let start = Start { pos: Pos::new(0, 0), heading: Some(Dir::S), straight: true };
        let found = search(&field, start, &mut { BUDGET }).unwrap();
        assert_eq!(found.path[1], Pos::new(1, 0));
    }
}
