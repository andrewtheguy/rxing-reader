use crate::{bits::BitMatrix, geometry::Point};

/// One of the two sides of a cursor, relative to the direction it faces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Right,
}

impl Side {
    const fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

/// Where [`Cursor::step_to_edge`] leaves the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EdgeStop {
    /// On the first pixel behind the edge.
    After,
    /// On the last pixel in front of the edge.
    Before,
}

/// A position and a heading in a black-and-white image, for walking along lines and around
/// the outlines of shapes.
///
/// The heading is scaled so that its larger component is ±1: one step moves one pixel along
/// the dominant axis and a fraction of a pixel along the other, as in Bresenham's algorithm.
/// The pixel under the cursor is the one its position falls in.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Cursor<'a> {
    image: &'a BitMatrix,
    pub(crate) position: Point,
    direction: Point,
}

impl<'a> Cursor<'a> {
    pub(crate) fn new(image: &'a BitMatrix, position: Point, direction: Point) -> Self {
        Self {
            image,
            position,
            direction: direction.bresenham_direction(),
        }
    }

    pub(crate) fn image(&self) -> &'a BitMatrix {
        self.image
    }

    /// The step the cursor takes when it moves forward.
    pub(crate) fn direction(&self) -> Point {
        self.direction
    }

    pub(crate) fn set_direction(&mut self, direction: Point) {
        self.direction = direction.bresenham_direction();
    }

    pub(crate) fn back(&self) -> Point {
        -self.direction
    }

    // y grows downwards, so a quarter turn to the left maps (x, y) to (y, -x)
    pub(crate) fn left(&self) -> Point {
        Point::new(self.direction.y, -self.direction.x)
    }

    pub(crate) fn right(&self) -> Point {
        Point::new(-self.direction.y, self.direction.x)
    }

    pub(crate) fn towards(&self, side: Side) -> Point {
        match side {
            Side::Left => self.left(),
            Side::Right => self.right(),
        }
    }

    pub(crate) fn turn_back(&mut self) {
        self.direction = self.back();
    }

    pub(crate) fn turn_left(&mut self) {
        self.direction = self.left();
    }

    pub(crate) fn turn_right(&mut self) {
        self.direction = self.right();
    }

    pub(crate) fn turn(&mut self, side: Side) {
        self.direction = self.towards(side);
    }

    /// The same position, facing the opposite way.
    pub(crate) fn reversed(mut self) -> Self {
        self.turn_back();
        self
    }

    pub(crate) fn is_inside(&self) -> bool {
        self.image.contains(self.position)
    }

    /// Whether the cursor is on a black pixel. Outside the image nothing is black.
    pub(crate) fn is_black(&self) -> bool {
        self.image.at(self.position)
    }

    /// The colour at `point` (`true` for black), or `None` outside the image.
    fn colour_at(&self, point: Point) -> Option<bool> {
        self.image.contains(point).then(|| self.image.at(point))
    }

    /// Looks one `step` away from the cursor. If what is there differs from the pixel under
    /// the cursor (another colour, or the outside of the image), returns the colour under the
    /// cursor. Returns `None` if there is no such edge, or if the cursor is outside the image.
    pub(crate) fn edge_towards(&self, step: Point) -> Option<bool> {
        let here = self.colour_at(self.position)?;
        (self.colour_at(self.position + step) != Some(here)).then_some(here)
    }

    /// Moves `distance` steps forward (backward if negative) and reports whether the cursor
    /// is still inside the image.
    pub(crate) fn step_by(&mut self, distance: f32) -> bool {
        self.position += self.direction * distance;
        self.is_inside()
    }

    pub(crate) fn step(&mut self) -> bool {
        self.step_by(1.0)
    }

    /// Walks forward across `edges` colour changes, taking at most `max_steps` steps if a
    /// limit is given. Leaving the image counts as a colour change, and ends the walk.
    ///
    /// Returns the number of steps the cursor moved, or `None` if the walk ended before
    /// crossing all edges or did not move the cursor at all. The cursor is moved to where the
    /// walk ended even then, except that a cursor without a heading stays put.
    pub(crate) fn step_to_edge(
        &mut self,
        edges: u32,
        max_steps: Option<i32>,
        stop: EdgeStop,
    ) -> Option<i32> {
        if self.direction == Point::default() {
            // a walk that goes nowhere would never find an edge
            return None;
        }
        let mut remaining = edges;
        let mut steps = 0;
        let mut last = self.colour_at(self.position);
        while remaining > 0 && max_steps.is_none_or(|max| steps < max) && last.is_some() {
            steps += 1;
            let colour = self.colour_at(self.position + self.direction * steps as f32);
            if colour != last {
                last = colour;
                remaining -= 1;
            }
        }
        if stop == EdgeStop::Before && steps > 0 {
            steps -= 1;
        }
        self.position += self.direction * steps as f32;
        (remaining == 0 && steps != 0).then_some(steps)
    }

    /// Moves one pixel along the outline of the shape the cursor is in, keeping the shape's
    /// edge on the given `side`. Turns to follow the outline as needed, and returns `false`
    /// if the cursor is boxed in or the step leaves the image.
    ///
    /// When an outline turns away from the cursor, the pixel on the corner is not adjacent to
    /// the edge on either side of it. `skip_corner` takes a second step in that case, around
    /// the corner, so that every pixel the cursor rests on touches the edge.
    pub(crate) fn step_along_edge(&mut self, side: Side, skip_corner: bool) -> bool {
        if self.edge_towards(self.towards(side)).is_none() {
            self.turn(side);
        } else if self.edge_towards(self.direction).is_some() {
            self.turn(side.opposite());
            if self.edge_towards(self.direction).is_some() {
                self.turn(side.opposite());
                if self.edge_towards(self.direction).is_some() {
                    return false;
                }
            }
        }

        let mut inside = self.step();
        if inside && skip_corner && self.edge_towards(self.towards(side)).is_none() {
            self.turn(side);
            inside = self.step();
        }
        inside
    }
}

/// Measures the lengths of successive runs of equal pixels along a row, a column or a
/// diagonal, starting from a cursor.
///
/// It does the same job as [`Cursor::step_to_edge`] with integer arithmetic only, for the
/// innermost loop of the finder pattern search.
#[derive(Debug, Clone)]
pub(crate) struct RunCounter<'a> {
    image: &'a BitMatrix,
    x: i32,
    y: i32,
    dx: i32,
    dy: i32,
    /// Steps left until the next one would leave the image; negative once outside.
    steps_to_border: i32,
}

impl<'a> RunCounter<'a> {
    /// Starts at the cursor's pixel, heading the cursor's way. The heading must be one of the
    /// eight directions with components -1, 0 and 1.
    ///
    /// Returns `None` if the cursor is outside the image.
    pub(crate) fn new(cursor: &Cursor<'a>) -> Option<Self> {
        let image = cursor.image();
        if !cursor.is_inside() {
            return None;
        }
        let width = i32::try_from(image.width()).ok()?;
        let height = i32::try_from(image.height()).ok()?;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the whole part of a position inside the image is a pixel index"
        )]
        let (x, y) = (cursor.position.x as i32, cursor.position.y as i32);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a direction along an axis has the components -1, 0 and 1"
        )]
        let (dx, dy) = (cursor.direction.x as i32, cursor.direction.y as i32);

        let steps_within = |position: i32, step: i32, size: i32| match step {
            0 => i32::MAX,
            1.. => size - 1 - position,
            _ => position,
        };
        Some(Self {
            image,
            x,
            y,
            dx,
            dy,
            steps_to_border: steps_within(x, dx, width).min(steps_within(y, dy, height)),
        })
    }

    /// Moves to the first pixel of the next run and returns the number of steps taken, which
    /// is the length of the part of the current run from the starting pixel on.
    ///
    /// The image border ends a run like a colour change does. Beyond the border every call
    /// reports a run of one pixel. Returns `None`, without moving, if the run does not end
    /// within `range` steps.
    pub(crate) fn step_to_next_edge(&mut self, range: i32) -> Option<i32> {
        let max_steps = self.steps_to_border.min(range);
        let mut steps = 1;
        while steps <= max_steps && self.pixel(steps) == self.pixel(0) {
            steps += 1;
        }
        if steps > max_steps && max_steps != self.steps_to_border {
            return None;
        }
        self.x += steps * self.dx;
        self.y += steps * self.dy;
        self.steps_to_border -= steps;
        Some(steps)
    }

    fn pixel(&self, steps: i32) -> bool {
        let x = usize::try_from(self.x + steps * self.dx);
        let y = usize::try_from(self.y + steps * self.dy);
        matches!((x, y), (Ok(x), Ok(y)) if self.image.get(x, y))
    }
}

#[cfg(test)]
mod tests {
    use super::{Cursor, EdgeStop, RunCounter, Side};
    use crate::{bits::BitMatrix, geometry::Point};

    const RIGHT: Point = Point::new(1.0, 0.0);
    const DOWN: Point = Point::new(0.0, 1.0);
    const LEFT: Point = Point::new(-1.0, 0.0);
    const UP: Point = Point::new(0.0, -1.0);

    fn strip() -> BitMatrix {
        //                 0123456789012
        BitMatrix::parse(&["..###..#####."])
    }

    #[test]
    fn heading_is_scaled_to_unit_steps() {
        let image = strip();
        let cursor = Cursor::new(&image, Point::new(0.5, 0.5), Point::new(6.0, -3.0));
        assert_eq!(cursor.direction(), Point::new(1.0, -0.5));

        let mut cursor = cursor;
        cursor.set_direction(Point::new(0.0, 4.0));
        assert_eq!(cursor.direction(), DOWN);
    }

    #[test]
    fn turns_are_quarter_turns_on_screen() {
        let image = strip();
        let mut cursor = Cursor::new(&image, Point::new(0.5, 0.5), RIGHT);
        assert_eq!(cursor.left(), UP);
        assert_eq!(cursor.right(), DOWN);
        assert_eq!(cursor.back(), LEFT);
        assert_eq!(cursor.towards(Side::Left), UP);
        assert_eq!(cursor.towards(Side::Right), DOWN);

        cursor.turn_right();
        assert_eq!(cursor.direction(), DOWN);
        cursor.turn_right();
        assert_eq!(cursor.direction(), LEFT);
        cursor.turn_left();
        assert_eq!(cursor.direction(), DOWN);
        cursor.turn_back();
        assert_eq!(cursor.direction(), UP);
        cursor.turn(Side::Right);
        assert_eq!(cursor.direction(), RIGHT);
        assert_eq!(cursor.reversed().direction(), LEFT);
    }

    #[test]
    fn stepping_reports_leaving_the_image() {
        let image = strip();
        let mut cursor = Cursor::new(&image, Point::new(10.5, 0.5), RIGHT);
        assert!(cursor.is_inside() && cursor.is_black());
        assert!(cursor.step_by(2.0));
        assert!(!cursor.is_black());
        assert!(!cursor.step());
        assert!(!cursor.is_inside() && !cursor.is_black());
        assert!(cursor.step_by(-1.0));
    }

    #[test]
    fn edges_are_seen_from_the_pixel_under_the_cursor() {
        let image = strip();
        let at = |x: f32| Cursor::new(&image, Point::new(x, 0.5), RIGHT);
        // inside a run: no edge either way
        assert_eq!(at(3.5).edge_towards(RIGHT), None);
        assert_eq!(at(3.5).edge_towards(LEFT), None);
        // last black pixel before white
        assert_eq!(at(4.5).edge_towards(RIGHT), Some(true));
        // first white pixel after black
        assert_eq!(at(5.5).edge_towards(LEFT), Some(false));
        // the border is an edge of whatever touches it
        assert_eq!(at(0.5).edge_towards(LEFT), Some(false));
        assert_eq!(at(0.5).edge_towards(UP), Some(false));
        assert_eq!(at(3.5).edge_towards(DOWN), Some(true));
        // a cursor outside the image sees no edges
        assert_eq!(at(-0.5).edge_towards(RIGHT), None);
    }

    #[test]
    fn step_to_edge_counts_colour_changes() {
        let image = strip();
        let start = Cursor::new(&image, Point::new(0.5, 0.5), RIGHT);

        let mut cursor = start;
        assert_eq!(cursor.step_to_edge(1, None, EdgeStop::After), Some(2));
        assert_eq!(cursor.position, Point::new(2.5, 0.5));

        let mut cursor = start;
        assert_eq!(cursor.step_to_edge(3, None, EdgeStop::After), Some(7));
        assert_eq!(cursor.position, Point::new(7.5, 0.5));

        let mut cursor = start;
        assert_eq!(cursor.step_to_edge(3, None, EdgeStop::Before), Some(6));
        assert_eq!(cursor.position, Point::new(6.5, 0.5));
    }

    #[test]
    fn step_to_edge_gives_up_at_the_step_limit() {
        let image = strip();
        let mut cursor = Cursor::new(&image, Point::new(0.5, 0.5), RIGHT);
        assert_eq!(cursor.step_to_edge(2, Some(4), EdgeStop::After), None);
        // the cursor stays where the walk ended
        assert_eq!(cursor.position, Point::new(4.5, 0.5));
        assert_eq!(cursor.step_to_edge(1, Some(1), EdgeStop::After), Some(1));
    }

    #[test]
    fn leaving_the_image_counts_as_one_last_edge() {
        let image = strip();
        let mut cursor = Cursor::new(&image, Point::new(8.5, 0.5), RIGHT);
        // black -> white, then white -> outside
        assert_eq!(cursor.step_to_edge(2, None, EdgeStop::After), Some(5));
        assert!(!cursor.is_inside());

        let mut cursor = Cursor::new(&image, Point::new(8.5, 0.5), RIGHT);
        assert_eq!(cursor.step_to_edge(3, None, EdgeStop::After), None);
    }

    #[test]
    fn stopping_before_an_adjacent_edge_does_not_count_as_a_move() {
        let image = strip();
        let mut cursor = Cursor::new(&image, Point::new(4.5, 0.5), RIGHT);
        assert_eq!(cursor.step_to_edge(1, None, EdgeStop::Before), None);
        assert_eq!(cursor.position, Point::new(4.5, 0.5));
    }

    /// A walk that starts outside the image used to move the cursor one step backwards when
    /// asked to stop before the edge.
    #[test]
    fn walk_from_outside_the_image_does_not_move() {
        let image = strip();
        let mut cursor = Cursor::new(&image, Point::new(-3.5, 0.5), RIGHT);
        assert_eq!(cursor.step_to_edge(1, None, EdgeStop::Before), None);
        assert_eq!(cursor.position, Point::new(-3.5, 0.5));
        assert_eq!(cursor.step_to_edge(1, Some(10), EdgeStop::After), None);
        assert_eq!(cursor.position, Point::new(-3.5, 0.5));
    }

    /// Without a step limit, a cursor with no heading used to test the same pixel forever.
    #[test]
    fn cursor_without_a_heading_finds_no_edge() {
        let image = strip();
        let mut cursor = Cursor::new(&image, Point::new(3.5, 0.5), Point::default());
        assert_eq!(cursor.step_to_edge(1, None, EdgeStop::After), None);
        assert_eq!(cursor.step_to_edge(1, Some(5), EdgeStop::Before), None);
        assert_eq!(cursor.position, Point::new(3.5, 0.5));
    }

    fn block() -> BitMatrix {
        BitMatrix::parse(&["........", ".####...", ".####...", ".####...", "........"])
    }

    /// Walks the outline until the cursor is back at its start, returning the pixels visited.
    fn walk_outline(mut cursor: Cursor<'_>, side: Side, skip_corner: bool) -> Vec<(usize, usize)> {
        let start = cursor.position;
        let mut visited = Vec::new();
        loop {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "the whole part of a position inside the image is a pixel index"
            )]
            visited.push((cursor.position.x as usize, cursor.position.y as usize));
            assert!(cursor.step_along_edge(side, skip_corner));
            assert!(visited.len() < 100, "outline walk does not close");
            if cursor.position == start {
                return visited;
            }
        }
    }

    #[test]
    fn walks_clockwise_around_the_inside_of_a_shape() {
        let image = block();
        // on the top edge of the block, heading right, with the edge (white) on the left
        let cursor = Cursor::new(&image, Point::new(1.0, 1.0), RIGHT);
        assert_eq!(
            walk_outline(cursor, Side::Left, false),
            [
                (1, 1),
                (2, 1),
                (3, 1),
                (4, 1),
                (4, 2),
                (4, 3),
                (3, 3),
                (2, 3),
                (1, 3),
                (1, 2),
            ]
        );
    }

    #[test]
    fn walks_around_the_outside_of_a_shape() {
        let image = block();
        // on the white pixel above the block's top-left corner, edge (black) on the right
        let cursor = Cursor::new(&image, Point::new(1.0, 0.0), RIGHT);
        let visited = walk_outline(cursor, Side::Right, false);
        // every white pixel touching the block, corners included
        assert_eq!(visited.len(), 18);
        assert!(visited.iter().all(|&(x, y)| !image.get(x, y)));
        for corner in [(0, 0), (5, 0), (5, 4), (0, 4)] {
            assert!(visited.contains(&corner), "{corner:?}");
        }

        // with corner skipping the diagonal corner pixels are left out
        let visited = walk_outline(cursor, Side::Right, true);
        assert_eq!(visited.len(), 14);
        for corner in [(0, 0), (5, 0), (5, 4), (0, 4)] {
            assert!(!visited.contains(&corner), "{corner:?}");
        }
    }

    #[test]
    fn cursor_boxed_in_on_all_sides_cannot_step() {
        let image = BitMatrix::parse(&["...", ".#.", "..."]);
        let mut cursor = Cursor::new(&image, Point::new(1.0, 1.0), RIGHT);
        assert!(!cursor.step_along_edge(Side::Left, false));
        assert!(!cursor.step_along_edge(Side::Right, true));
    }

    fn counter_at(image: &BitMatrix, x: f32, y: f32, heading: Point) -> RunCounter<'_> {
        RunCounter::new(&Cursor::new(image, Point::new(x, y), heading)).unwrap()
    }

    #[test]
    fn run_counter_measures_successive_runs() {
        let image = strip();
        let mut runs = counter_at(&image, 0.0, 0.0, RIGHT);
        assert_eq!(runs.step_to_next_edge(100), Some(2));
        assert_eq!(runs.step_to_next_edge(100), Some(3));
        assert_eq!(runs.step_to_next_edge(100), Some(2));
        assert_eq!(runs.step_to_next_edge(100), Some(5));

        // starting in the middle of a run counts from the starting pixel
        let mut runs = counter_at(&image, 9.0, 0.0, LEFT);
        assert_eq!(runs.step_to_next_edge(100), Some(3));
        assert_eq!(runs.step_to_next_edge(100), Some(2));
    }

    #[test]
    fn run_counter_respects_the_range() {
        let image = strip();
        let mut runs = counter_at(&image, 7.0, 0.0, RIGHT);
        assert_eq!(runs.step_to_next_edge(4), None);
        assert_eq!(runs.step_to_next_edge(0), None);
        assert_eq!(runs.step_to_next_edge(-3), None);
        // a failed attempt does not move the counter
        assert_eq!(runs.step_to_next_edge(5), Some(5));
    }

    #[test]
    fn image_border_ends_a_run() {
        let image = strip();
        let mut runs = counter_at(&image, 7.0, 0.0, RIGHT);
        assert_eq!(runs.step_to_next_edge(100), Some(5));
        // the last white pixel, then the border
        assert_eq!(runs.step_to_next_edge(100), Some(1));
        // beyond the border every call sees a one-pixel run
        assert_eq!(runs.step_to_next_edge(100), Some(1));
        assert_eq!(runs.step_to_next_edge(100), Some(1));
    }

    #[test]
    fn run_counter_follows_columns_and_diagonals() {
        let image = BitMatrix::parse(&["#....", ".#...", "..#..", "...#.", "....#"]);
        let mut diagonal = counter_at(&image, 0.0, 0.0, Point::new(1.0, 1.0));
        assert_eq!(diagonal.step_to_next_edge(100), Some(5));

        let mut column = counter_at(&image, 2.0, 0.0, DOWN);
        assert_eq!(column.step_to_next_edge(100), Some(2));
        assert_eq!(column.step_to_next_edge(100), Some(1));
        assert_eq!(column.step_to_next_edge(100), Some(2));

        let mut anti_diagonal = counter_at(&image, 4.0, 0.0, Point::new(-1.0, 1.0));
        assert_eq!(anti_diagonal.step_to_next_edge(100), Some(2));
        assert_eq!(anti_diagonal.step_to_next_edge(100), Some(1));
        assert_eq!(anti_diagonal.step_to_next_edge(100), Some(2));
    }

    /// The start position used to be validated by its row-major index alone, so a cursor to
    /// the left or right of the image was taken to be on a neighbouring row.
    #[test]
    fn run_counter_needs_a_start_inside_the_image() {
        let image = block();
        let outside = [
            Point::new(-1.0, 2.0),
            Point::new(8.0, 2.0),
            Point::new(3.0, -1.0),
            Point::new(3.0, 5.0),
        ];
        for position in outside {
            let cursor = Cursor::new(&image, position, RIGHT);
            assert!(RunCounter::new(&cursor).is_none(), "{position:?}");
        }
        assert!(RunCounter::new(&Cursor::new(&image, Point::new(7.0, 4.0), RIGHT)).is_some());
    }
}
