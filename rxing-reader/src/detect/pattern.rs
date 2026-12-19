//! Recognising the 1:1:3:1:1 sequence of dark and light runs that any straight line through
//! the middle of a finder pattern crosses.

/// The number of runs in the sequence: dark, light, dark (the centre), light, dark.
pub(crate) const RUNS: usize = 5;

/// The widths of the five runs in modules.
const MODULES: [f64; RUNS] = [1.0, 1.0, 3.0, 1.0, 1.0];
const DARK_MODULES: f64 = 5.0;
const LIGHT_MODULES: f64 = 2.0;

/// The width of the light area in front of a pattern, as a fraction of the width of a light
/// module, that a pattern found while scanning a row needs.
const MIN_QUIET_ZONE: f32 = 0.1;

/// Whether five consecutive run lengths have the proportions of a finder pattern.
///
/// Dark and light runs are measured against separate module sizes, since blooming or ink
/// spread widens one colour at the cost of the other; the two sizes may differ by up to a
/// factor of four. `quiet_zone` is the length of the light run in front of the pattern, if
/// one is required.
pub(crate) fn is_finder_pattern<T>(runs: &[T; RUNS], quiet_zone: Option<f32>) -> bool
where
    T: Copy + Into<f64>,
{
    let runs: [f64; RUNS] = runs.map(Into::into);
    let dark_module = (runs[0] + runs[2] + runs[4]) / DARK_MODULES;
    let light_module = (runs[1] + runs[3]) / LIGHT_MODULES;
    if dark_module + light_module == 0.0 {
        return false;
    }
    if dark_module.max(light_module) > 4.0 * dark_module.min(light_module) {
        return false;
    }
    // compared in single precision like the reference implementation, so that borderline
    // patterns are judged the same way
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the width of a module, which single precision holds"
    )]
    let narrowest_quiet_zone = MIN_QUIET_ZONE * light_module as f32;
    if quiet_zone.is_some_and(|quiet_zone| quiet_zone < narrowest_quiet_zone) {
        return false;
    }

    let dark_tolerance = dark_module * 0.75 + 0.5;
    let light_tolerance = light_module / 3.0 + 0.5;
    runs.iter()
        .zip(MODULES)
        .enumerate()
        .all(|(index, (run, modules))| {
            let (module, tolerance) = if index % 2 == 0 {
                (dark_module, dark_tolerance)
            } else {
                (light_module, light_tolerance)
            };
            (run - modules * module).abs() <= tolerance
        })
}

/// A place in a row of an image where the runs look like a slice through a finder pattern.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RowCandidate {
    /// The x coordinate of the middle of the centre run.
    pub(crate) center: f32,
    /// The length of the five runs together, in pixels.
    pub(crate) width: u32,
}

/// The lengths of the runs of equal pixels in one row of an image.
///
/// Light and dark runs alternate, and the first and the last run are light: a row that starts
/// or ends with a dark pixel gets a light run of length zero there. A row without pixels has
/// no runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RunLengths(Vec<u32>);

impl RunLengths {
    /// Measures the runs in a row of pixels, where `true` is dark.
    pub(crate) fn of(pixels: impl IntoIterator<Item = bool>) -> Self {
        let mut runs = Vec::new();
        let mut dark = false;
        let mut length: u32 = 0;
        let mut empty = true;
        for pixel in pixels {
            empty = false;
            if pixel != dark {
                runs.push(length);
                length = 0;
                dark = pixel;
            }
            // a run longer than `u32::MAX` pixels is cut short instead of overflowing
            length = length.saturating_add(1);
        }
        if !empty {
            runs.push(length);
            if dark {
                runs.push(0);
            }
        }
        Self(runs)
    }

    /// The places in the row that look like a slice through a finder pattern, from left to
    /// right. A candidate starts no earlier than the last dark run of the one before it.
    pub(crate) fn finder_candidates(&self) -> FinderCandidates<'_> {
        FinderCandidates {
            runs: &self.0,
            index: 1,
            pixels_in_front: self.0.first().copied().map_or(0, u64::from),
        }
    }
}

/// Iterator returned by [`RunLengths::finder_candidates`].
#[derive(Debug, Clone)]
pub(crate) struct FinderCandidates<'a> {
    runs: &'a [u32],
    /// The index of the dark run the next window starts with.
    index: usize,
    /// The number of pixels in the runs before `index`.
    pixels_in_front: u64,
}

impl FinderCandidates<'_> {
    fn advance(&mut self, runs: usize) {
        let skipped = self.runs.iter().skip(self.index).take(runs);
        self.pixels_in_front += skipped.copied().map(u64::from).sum::<u64>();
        self.index += runs;
    }
}

impl Iterator for FinderCandidates<'_> {
    type Item = RowCandidate;

    fn next(&mut self) -> Option<RowCandidate> {
        loop {
            let window: &[u32; RUNS] = self
                .runs
                .get(self.index..self.index + RUNS)?
                .try_into()
                .ok()?;
            // the first dark run of a row may touch the image border
            let quiet_zone = (self.index > 1).then(|| self.runs[self.index - 1] as f32);

            // a cheap test first: the centre is much wider than every other run
            let [dark_a, light_a, center, light_b, dark_b] = window.map(u64::from);
            let plausible = center >= 2 * dark_a.max(dark_b) && center >= light_a.max(light_b);
            if plausible && is_finder_pattern(window, quiet_zone) {
                let candidate = RowCandidate {
                    center: self.pixels_in_front as f32
                        + window[0] as f32
                        + window[1] as f32
                        + window[2] as f32 / 2.0,
                    width: window.iter().fold(0, |sum, &run| sum.saturating_add(run)),
                };
                // continue behind the centre: its right half cannot start another pattern
                self.advance(4);
                return Some(candidate);
            }
            self.advance(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{RowCandidate, RunLengths, is_finder_pattern};

    fn runs_of(row: &str) -> RunLengths {
        RunLengths::of(row.chars().map(|pixel| pixel == '#'))
    }

    fn candidates(row: &str) -> Vec<RowCandidate> {
        runs_of(row).finder_candidates().collect()
    }

    /// A row made of runs given as (pixel, length).
    fn row_of(runs: &[(char, usize)]) -> String {
        runs.iter()
            .map(|&(pixel, length)| pixel.to_string().repeat(length))
            .collect()
    }

    #[test]
    fn run_lengths_start_and_end_with_a_light_run() {
        assert_eq!(runs_of("").0, [] as [u32; 0]);
        assert_eq!(runs_of("....").0, [4]);
        assert_eq!(runs_of("####").0, [0, 4, 0]);
        assert_eq!(runs_of("..##.").0, [2, 2, 1]);
        assert_eq!(runs_of("#..##").0, [0, 1, 2, 2, 0]);
        assert_eq!(runs_of(".#.#.#").0, [1, 1, 1, 1, 1, 1, 0]);
    }

    proptest! {
        #[test]
        fn run_lengths_describe_the_row(row in proptest::collection::vec(any::<bool>(), 0..200)) {
            let runs = RunLengths::of(row.iter().copied()).0;
            prop_assert_eq!(runs.iter().map(|&run| run as usize).sum::<usize>(), row.len());
            prop_assert_eq!(runs.is_empty(), row.is_empty());
            if !row.is_empty() {
                prop_assert_eq!(runs.len() % 2, 1);
                // only the first and the last run can be empty
                let inner = runs.iter().skip(1).rev().skip(1);
                prop_assert!(inner.into_iter().all(|&run| run > 0));
            }
            let mut rebuilt = Vec::new();
            for (index, &run) in runs.iter().enumerate() {
                rebuilt.extend(std::iter::repeat_n(index % 2 == 1, run as usize));
            }
            prop_assert_eq!(rebuilt, row);
        }

        #[test]
        fn exact_patterns_match_at_every_scale(module in 1_u32..200) {
            let runs = [module, module, 3 * module, module, module];
            prop_assert!(is_finder_pattern(&runs, None));
            prop_assert!(is_finder_pattern(&runs, Some(module as f32)));
        }

        #[test]
        fn candidates_come_from_left_to_right(row in proptest::collection::vec(any::<bool>(), 0..300)) {
            let mut previous_center = 0.0_f32;
            for candidate in RunLengths::of(row.iter().copied()).finder_candidates() {
                prop_assert!((6..=row.len()).contains(&(candidate.width as usize)));
                prop_assert!(candidate.center > previous_center);
                prop_assert!(candidate.center < row.len() as f32);
                previous_center = candidate.center;
            }
        }
    }

    #[test]
    fn distorted_patterns_match_within_tolerance() {
        // dark runs one pixel wider, light runs one pixel narrower, as after blooming
        assert!(is_finder_pattern(&[5, 3, 13, 3, 5], None));
        // one side of the pattern slightly squeezed
        assert!(is_finder_pattern(&[3, 4, 12, 4, 5], None));
        // signed step counts are accepted as well
        assert!(is_finder_pattern(&[2_i32, 2, 6, 2, 2], None));
    }

    #[test]
    fn wrong_proportions_are_rejected() {
        // five equal runs
        assert!(!is_finder_pattern(&[4, 4, 4, 4, 4], None));
        // centre too wide
        assert!(!is_finder_pattern(&[4, 4, 40, 4, 4], None));
        // one outer dark run far too wide
        assert!(!is_finder_pattern(&[12, 4, 12, 4, 4], None));
        // one light run missing
        assert!(!is_finder_pattern(&[4, 0, 12, 8, 4], None));
        // light modules more than four times as wide as dark ones
        assert!(!is_finder_pattern(&[1, 5, 3, 5, 1], None));
        assert!(!is_finder_pattern(&[0, 0, 0, 0, 0], None));
    }

    #[test]
    fn quiet_zone_is_checked_only_when_given() {
        let runs = [10, 10, 30, 10, 10];
        assert!(is_finder_pattern(&runs, None));
        assert!(is_finder_pattern(&runs, Some(1.5)));
        assert!(is_finder_pattern(&runs, Some(40.0)));
        assert!(!is_finder_pattern(&runs, Some(0.5)));
        assert!(!is_finder_pattern(&runs, Some(0.0)));
    }

    #[test]
    fn finds_a_pattern_in_the_middle_of_a_row() {
        //   0         1         2
        //   0123456789012345678901234
        let row = "....##..######..##.......";
        assert_eq!(
            candidates(row),
            [RowCandidate {
                center: 11.0,
                width: 14
            }]
        );
    }

    #[test]
    fn pattern_may_touch_either_end_of_the_row() {
        let at_start = "#.###.#....";
        assert_eq!(
            candidates(at_start),
            [RowCandidate {
                center: 3.5,
                width: 7
            }]
        );
        let at_end = "....#.###.#";
        assert_eq!(
            candidates(at_end),
            [RowCandidate {
                center: 7.5,
                width: 7
            }]
        );
    }

    #[test]
    fn pattern_behind_a_dark_run_needs_a_quiet_zone() {
        // the first window (4, 2, 10, 10, 30) is no pattern; the second one starts right
        // behind the two-pixel gap, which is wide enough for modules of ten pixels
        let row = row_of(&[
            ('#', 4),
            ('.', 2),
            ('#', 10),
            ('.', 10),
            ('#', 30),
            ('.', 10),
            ('#', 10),
            ('.', 3),
            ('#', 2),
        ]);
        assert_eq!(
            candidates(&row),
            [RowCandidate {
                center: 41.0,
                width: 70
            }]
        );

        // a gap of less than a tenth of a module is no quiet zone
        let pattern = [
            ('#', 20),
            ('.', 20),
            ('#', 60),
            ('.', 20),
            ('#', 20),
            ('.', 5),
        ];
        let behind_gap = |gap| row_of(&[&[('#', 400), ('.', gap)], &pattern[..]].concat());
        assert_eq!(candidates(&behind_gap(1)), []);
        assert_eq!(candidates(&behind_gap(3)).len(), 1);
    }

    #[test]
    fn adjacent_patterns_are_both_found() {
        let pattern = "#.###.#";
        let row = format!("..{pattern}...{pattern}.");
        let found = candidates(&row);
        assert_eq!(
            found,
            [
                RowCandidate {
                    center: 5.5,
                    width: 7
                },
                RowCandidate {
                    center: 15.5,
                    width: 7
                }
            ]
        );
    }

    #[test]
    fn rows_without_a_pattern_yield_nothing() {
        for row in [
            "",
            ".",
            "#",
            "........",
            "########",
            "#.#.#.#.#.#.#",
            "..###..###..",
        ] {
            assert_eq!(candidates(row), [], "{row:?}");
        }
    }

    /// Run lengths used to be 16 bits wide, so sums over a long row overflowed.
    #[test]
    fn rows_wider_than_sixteen_bits_are_measured_exactly() {
        let module = 20_000;
        let mut row = vec![false; 70_000];
        for (dark, modules) in [(true, 1), (false, 1), (true, 3), (false, 1), (true, 1)] {
            row.extend(std::iter::repeat_n(dark, modules * module));
        }
        row.extend(std::iter::repeat_n(false, 10));

        let found: Vec<RowCandidate> = RunLengths::of(row).finder_candidates().collect();
        assert_eq!(
            found,
            [RowCandidate {
                center: 70_000.0 + 3.5 * 20_000.0,
                width: 140_000
            }]
        );
    }
}
