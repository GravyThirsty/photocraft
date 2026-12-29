//! Cutting a closed outline along a straight line, curves included.
use photocraft_doc::{Knot, Path, Subpath};
use photocraft_geom::Point;
use photocraft_vector as vector;

/// Shorter pieces than this, in pixels, are what a cut through a corner leaves of an edge.
const TINY: f64 = 1e-6;
/// How many parts of a curve are searched for a crossing each.
const STEPS: usize = 64;

/// One edge of an outline, or the part of it on one side of the cut.
#[derive(Clone, Copy)]
struct Piece {
    curve: [Point; 4],
    straight: bool,
    /// Whether the outline is smooth where the piece starts.
    smooth: bool,
}

fn lerp(a: Point, b: Point, t: f64) -> Point {
    Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

impl Piece {
    fn at(&self, t: f64) -> Point {
        let [a, b, c, d] = self.curve;
        if self.straight {
            return lerp(a, d, t);
        }
        let (ab, bc, cd) = (lerp(a, b, t), lerp(b, c, t), lerp(c, d, t));
        lerp(lerp(ab, bc, t), lerp(bc, cd, t), t)
    }

    fn split(&self, t: f64) -> [Piece; 2] {
        let [a, b, c, d] = self.curve;
        if self.straight {
            let m = lerp(a, d, t);
            return [Piece { curve: [a, a, m, m], ..*self }, Piece { curve: [m, m, d, d], smooth: false, ..*self }];
        }
        let (ab, bc, cd) = (lerp(a, b, t), lerp(b, c, t), lerp(c, d, t));
        let (abc, bcd) = (lerp(ab, bc, t), lerp(bc, cd, t));
        let m = lerp(abc, bcd, t);
        [Piece { curve: [a, ab, abc, m], ..*self }, Piece { curve: [m, bcd, cd, d], smooth: true, ..*self }]
    }

    fn is_tiny(&self) -> bool {
        let a = self.curve[0];
        self.curve.iter().all(|p| (p.x - a.x).hypot(p.y - a.y) < TINY)
    }

    /// Where the piece crosses the line `side` is zero on, in order.
    fn crossings(&self, side: &impl Fn(Point) -> f64) -> Vec<f64> {
        let steps = if self.straight { 1 } else { STEPS };
        let kept = |t: f64| side(self.at(t)) >= 0.0;
        let mut out = Vec::new();
        for i in 0..steps {
            let (mut lo, mut hi) = (i as f64 / steps as f64, (i + 1) as f64 / steps as f64);
            let before = kept(lo);
            if before == kept(hi) {
                continue;
            }
            for _ in 0..60 {
                let mid = (lo + hi) / 2.0;
                if kept(mid) == before { lo = mid } else { hi = mid }
            }
            out.push((lo + hi) / 2.0);
        }
        out
    }
}

/// The part of closed outline `sub` on the side of the line through `at` that `normal` points to, closed along the
/// line. `None` when nothing of any size lies there. An outline the line crosses more than twice would fall into
/// several parts on one side, which one panel can't be, so that is refused.
pub fn keep_side(sub: &Subpath, at: Point, normal: Point) -> Result<Option<Subpath>, &'static str> {
    let side = |p: Point| (p.x - at.x) * normal.x + (p.y - at.y) * normal.y;
    let mut pieces = Vec::new();
    for (curve, knot) in sub.segments().into_iter().zip(&sub.knots) {
        let [a, b, c, d] = curve;
        let mut rest = Piece { curve, straight: a == b && c == d, smooth: knot.smooth };
        let mut done = 0.0;
        for t in rest.crossings(&side) {
            // The crossings are places on the whole edge; `rest` starts at the last one.
            let [head, tail] = rest.split((t - done) / (1.0 - done));
            pieces.push(head);
            (rest, done) = (tail, t);
        }
        pieces.push(rest);
    }
    let pieces: Vec<(Piece, bool)> = pieces.into_iter().filter(|p| !p.is_tiny()).map(|p| (p, side(p.at(0.5)) >= 0.0)).collect();
    let n = pieces.len();
    let starts: Vec<usize> = (0..n).filter(|&i| pieces[i].1 && !pieces[(i + n - 1) % n].1).collect();
    let start = match starts.as_slice() {
        [] => return Ok(pieces.first().is_some_and(|p| p.1).then(|| sub.clone())),
        [start] => *start,
        _ => return Err("the line crosses the panel's outline more than twice"),
    };
    let run: Vec<Piece> = (0..n).map(|i| pieces[(start + i) % n]).take_while(|p| p.1).map(|p| p.0).collect();
    let mut knots: Vec<Knot> = Vec::with_capacity(run.len() + 1);
    for (i, piece) in run.iter().enumerate() {
        let [a, out_ctrl, _, _] = piece.curve;
        let in_ctrl = i.checked_sub(1).map_or(a, |k| run[k].curve[2]);
        knots.push(Knot { anchor: a, in_ctrl, out_ctrl, smooth: i > 0 && piece.smooth });
    }
    if let Some(last) = run.last() {
        let [_, _, in_ctrl, d] = last.curve;
        knots.push(Knot { anchor: d, in_ctrl, out_ctrl: d, smooth: false });
    }
    let cut = Subpath { closed: true, knots, op: sub.op };
    Ok(has_area(&cut).then_some(cut))
}

/// Whether the outline encloses about a pixel or more.
pub fn has_area(sub: &Subpath) -> bool {
    let points: Vec<Point> = sub
        .segments()
        .into_iter()
        .flat_map(|curve| {
            let p = Piece { curve, straight: false, smooth: false };
            (0..8).map(move |i| p.at(f64::from(i) / 8.0))
        })
        .collect();
    let twice: f64 = (0..points.len()).map(|i| (points[i], points[(i + 1) % points.len()])).map(|(a, b)| a.x * b.y - b.x * a.y).sum();
    twice.abs() >= 2.0
}

/// Whether `at` lies inside `path`, by the even-odd rule.
pub fn holds(path: &Path, at: Point) -> bool {
    let mut inside = false;
    for line in vector::flatten::flatten_path(path, 0.1) {
        let ends = line.pts.iter().skip(1).chain(line.pts.first());
        for (&(x0, y0), &(x1, y1)) in line.pts.iter().zip(ends) {
            if (y0 > at.y) != (y1 > at.y) && at.x < (x1 - x0) * (at.y - y0) / (y1 - y0) + x0 {
                inside = !inside;
            }
        }
    }
    inside
}
