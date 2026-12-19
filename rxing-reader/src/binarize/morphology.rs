use crate::bits::BitMatrix;

/// Applies a 3×3 morphological closing: a dilation, which sets every pixel that has a set
/// pixel among itself and its eight neighbours, followed by an erosion, which keeps only the
/// pixels whose whole neighbourhood is set.
///
/// The net effect is to fill holes and gaps up to two pixels wide in dark areas, which helps
/// with noisy photographs, while leaving larger shapes as they were.
///
/// The filter needs a full neighbourhood, so it treats the two outermost rings of pixels
/// specially: the outermost ring is left as it was, and the ring inside it is cleared.
/// Matrices smaller than 3×3 are left unchanged.
pub(crate) fn close(matrix: &mut BitMatrix) {
    if matrix.width() < 3 || matrix.height() < 3 {
        return;
    }
    let mut dilated = BitMatrix::new(matrix.width(), matrix.height());
    filter_interior(matrix, &mut dilated, |set_neighbours| set_neighbours > 0);
    filter_interior(&dilated, matrix, |set_neighbours| set_neighbours == 9);
}

/// Sets every pixel of `output` that is not on the outermost ring according to how many of
/// the nine pixels around the same position in `input` are set.
fn filter_interior(input: &BitMatrix, output: &mut BitMatrix, keep: impl Fn(usize) -> bool) {
    for y in 1..input.height() - 1 {
        for x in 1..input.width() - 1 {
            let set_neighbours = (y - 1..=y + 1)
                .flat_map(|ny| (x - 1..=x + 1).map(move |nx| (nx, ny)))
                .filter(|&(nx, ny)| input.get(nx, ny))
                .count();
            output.assign(x, y, keep(set_neighbours));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::close;
    use crate::bits::BitMatrix;

    fn closed(rows: &[&str]) -> Vec<String> {
        let mut matrix = BitMatrix::parse(rows);
        close(&mut matrix);
        matrix.render()
    }

    #[test]
    fn pinholes_are_filled() {
        let rows = [
            ".........",
            ".........",
            "..#####..",
            "..##.##..",
            "..#####..",
            ".........",
            ".........",
        ];
        let mut expected = rows.map(String::from);
        expected[3] = "..#####..".into();
        assert_eq!(closed(&rows), expected);
    }

    #[test]
    fn narrow_gaps_are_bridged() {
        let rows = [
            ".............",
            ".............",
            "..###.####...",
            "..###.####...",
            "..###..###...",
            ".............",
            ".............",
        ];
        assert_eq!(
            closed(&rows),
            [
                ".............",
                ".............",
                "..########...",
                "..########...",
                "..########...",
                ".............",
                ".............",
            ]
        );
    }

    #[test]
    fn gaps_of_three_pixels_stay_open() {
        let rows = [
            ".............",
            ".............",
            "..###...###..",
            "..###...###..",
            "..###...###..",
            ".............",
            ".............",
        ];
        assert_eq!(closed(&rows), rows);
    }

    #[test]
    fn shapes_away_from_the_border_keep_their_outline() {
        let rows = [
            "..........",
            "..........",
            "..#.......",
            "..##......",
            "..###.....",
            "..####....",
            "..........",
            "..........",
        ];
        assert_eq!(closed(&rows), rows);
    }

    #[test]
    fn outermost_ring_is_kept_and_the_next_ring_is_cleared() {
        let rows = ["#####", "#####", "#####", "#####", "#####"];
        assert_eq!(closed(&rows), ["#####", "#...#", "#.#.#", "#...#", "#####"]);
    }

    #[test]
    fn matrices_without_an_interior_are_left_alone() {
        for rows in [&["##", "#."][..], &["#.#.#"], &["#", ".", "#"]] {
            assert_eq!(closed(rows), rows);
        }
        let mut empty = BitMatrix::new(0, 0);
        close(&mut empty);
        assert_eq!(empty, BitMatrix::new(0, 0));
    }

    #[test]
    fn closing_twice_changes_nothing_more() {
        let rows = [
            "............",
            "............",
            "..###.###...",
            "..#.#.###...",
            "..###.###...",
            "........#...",
            "............",
            "............",
        ];
        let once = closed(&rows);
        let once_refs: Vec<&str> = once.iter().map(String::as_str).collect();
        assert_eq!(closed(&once_refs), once);
    }
}
