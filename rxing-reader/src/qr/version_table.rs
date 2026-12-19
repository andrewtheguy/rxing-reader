//! The parameters of the forty symbol versions, from ISO/IEC 18004:2006, tables 9 and E.1.

use super::version::{Version, blocks, version};

/// Every version, in order: version `n` is at index `n - 1`.
///
/// Each row of error correction blocks reads: error correction codewords per block, number
/// of short blocks, data codewords in a short block, number of long blocks. The rows are for
/// the levels L, M, Q and H.
pub(super) static VERSIONS: [Version; 40] = [
    version(
        1,
        &[],
        [
            blocks(7, 1, 19, 0),
            blocks(10, 1, 16, 0),
            blocks(13, 1, 13, 0),
            blocks(17, 1, 9, 0),
        ],
    ),
    version(
        2,
        &[6, 18],
        [
            blocks(10, 1, 34, 0),
            blocks(16, 1, 28, 0),
            blocks(22, 1, 22, 0),
            blocks(28, 1, 16, 0),
        ],
    ),
    version(
        3,
        &[6, 22],
        [
            blocks(15, 1, 55, 0),
            blocks(26, 1, 44, 0),
            blocks(18, 2, 17, 0),
            blocks(22, 2, 13, 0),
        ],
    ),
    version(
        4,
        &[6, 26],
        [
            blocks(20, 1, 80, 0),
            blocks(18, 2, 32, 0),
            blocks(26, 2, 24, 0),
            blocks(16, 4, 9, 0),
        ],
    ),
    version(
        5,
        &[6, 30],
        [
            blocks(26, 1, 108, 0),
            blocks(24, 2, 43, 0),
            blocks(18, 2, 15, 2),
            blocks(22, 2, 11, 2),
        ],
    ),
    version(
        6,
        &[6, 34],
        [
            blocks(18, 2, 68, 0),
            blocks(16, 4, 27, 0),
            blocks(24, 4, 19, 0),
            blocks(28, 4, 15, 0),
        ],
    ),
    version(
        7,
        &[6, 22, 38],
        [
            blocks(20, 2, 78, 0),
            blocks(18, 4, 31, 0),
            blocks(18, 2, 14, 4),
            blocks(26, 4, 13, 1),
        ],
    ),
    version(
        8,
        &[6, 24, 42],
        [
            blocks(24, 2, 97, 0),
            blocks(22, 2, 38, 2),
            blocks(22, 4, 18, 2),
            blocks(26, 4, 14, 2),
        ],
    ),
    version(
        9,
        &[6, 26, 46],
        [
            blocks(30, 2, 116, 0),
            blocks(22, 3, 36, 2),
            blocks(20, 4, 16, 4),
            blocks(24, 4, 12, 4),
        ],
    ),
    version(
        10,
        &[6, 28, 50],
        [
            blocks(18, 2, 68, 2),
            blocks(26, 4, 43, 1),
            blocks(24, 6, 19, 2),
            blocks(28, 6, 15, 2),
        ],
    ),
    version(
        11,
        &[6, 30, 54],
        [
            blocks(20, 4, 81, 0),
            blocks(30, 1, 50, 4),
            blocks(28, 4, 22, 4),
            blocks(24, 3, 12, 8),
        ],
    ),
    version(
        12,
        &[6, 32, 58],
        [
            blocks(24, 2, 92, 2),
            blocks(22, 6, 36, 2),
            blocks(26, 4, 20, 6),
            blocks(28, 7, 14, 4),
        ],
    ),
    version(
        13,
        &[6, 34, 62],
        [
            blocks(26, 4, 107, 0),
            blocks(22, 8, 37, 1),
            blocks(24, 8, 20, 4),
            blocks(22, 12, 11, 4),
        ],
    ),
    version(
        14,
        &[6, 26, 46, 66],
        [
            blocks(30, 3, 115, 1),
            blocks(24, 4, 40, 5),
            blocks(20, 11, 16, 5),
            blocks(24, 11, 12, 5),
        ],
    ),
    version(
        15,
        &[6, 26, 48, 70],
        [
            blocks(22, 5, 87, 1),
            blocks(24, 5, 41, 5),
            blocks(30, 5, 24, 7),
            blocks(24, 11, 12, 7),
        ],
    ),
    version(
        16,
        &[6, 26, 50, 74],
        [
            blocks(24, 5, 98, 1),
            blocks(28, 7, 45, 3),
            blocks(24, 15, 19, 2),
            blocks(30, 3, 15, 13),
        ],
    ),
    version(
        17,
        &[6, 30, 54, 78],
        [
            blocks(28, 1, 107, 5),
            blocks(28, 10, 46, 1),
            blocks(28, 1, 22, 15),
            blocks(28, 2, 14, 17),
        ],
    ),
    version(
        18,
        &[6, 30, 56, 82],
        [
            blocks(30, 5, 120, 1),
            blocks(26, 9, 43, 4),
            blocks(28, 17, 22, 1),
            blocks(28, 2, 14, 19),
        ],
    ),
    version(
        19,
        &[6, 30, 58, 86],
        [
            blocks(28, 3, 113, 4),
            blocks(26, 3, 44, 11),
            blocks(26, 17, 21, 4),
            blocks(26, 9, 13, 16),
        ],
    ),
    version(
        20,
        &[6, 34, 62, 90],
        [
            blocks(28, 3, 107, 5),
            blocks(26, 3, 41, 13),
            blocks(30, 15, 24, 5),
            blocks(28, 15, 15, 10),
        ],
    ),
    version(
        21,
        &[6, 28, 50, 72, 94],
        [
            blocks(28, 4, 116, 4),
            blocks(26, 17, 42, 0),
            blocks(28, 17, 22, 6),
            blocks(30, 19, 16, 6),
        ],
    ),
    version(
        22,
        &[6, 26, 50, 74, 98],
        [
            blocks(28, 2, 111, 7),
            blocks(28, 17, 46, 0),
            blocks(30, 7, 24, 16),
            blocks(24, 34, 13, 0),
        ],
    ),
    version(
        23,
        &[6, 30, 54, 78, 102],
        [
            blocks(30, 4, 121, 5),
            blocks(28, 4, 47, 14),
            blocks(30, 11, 24, 14),
            blocks(30, 16, 15, 14),
        ],
    ),
    version(
        24,
        &[6, 28, 54, 80, 106],
        [
            blocks(30, 6, 117, 4),
            blocks(28, 6, 45, 14),
            blocks(30, 11, 24, 16),
            blocks(30, 30, 16, 2),
        ],
    ),
    version(
        25,
        &[6, 32, 58, 84, 110],
        [
            blocks(26, 8, 106, 4),
            blocks(28, 8, 47, 13),
            blocks(30, 7, 24, 22),
            blocks(30, 22, 15, 13),
        ],
    ),
    version(
        26,
        &[6, 30, 58, 86, 114],
        [
            blocks(28, 10, 114, 2),
            blocks(28, 19, 46, 4),
            blocks(28, 28, 22, 6),
            blocks(30, 33, 16, 4),
        ],
    ),
    version(
        27,
        &[6, 34, 62, 90, 118],
        [
            blocks(30, 8, 122, 4),
            blocks(28, 22, 45, 3),
            blocks(30, 8, 23, 26),
            blocks(30, 12, 15, 28),
        ],
    ),
    version(
        28,
        &[6, 26, 50, 74, 98, 122],
        [
            blocks(30, 3, 117, 10),
            blocks(28, 3, 45, 23),
            blocks(30, 4, 24, 31),
            blocks(30, 11, 15, 31),
        ],
    ),
    version(
        29,
        &[6, 30, 54, 78, 102, 126],
        [
            blocks(30, 7, 116, 7),
            blocks(28, 21, 45, 7),
            blocks(30, 1, 23, 37),
            blocks(30, 19, 15, 26),
        ],
    ),
    version(
        30,
        &[6, 26, 52, 78, 104, 130],
        [
            blocks(30, 5, 115, 10),
            blocks(28, 19, 47, 10),
            blocks(30, 15, 24, 25),
            blocks(30, 23, 15, 25),
        ],
    ),
    version(
        31,
        &[6, 30, 56, 82, 108, 134],
        [
            blocks(30, 13, 115, 3),
            blocks(28, 2, 46, 29),
            blocks(30, 42, 24, 1),
            blocks(30, 23, 15, 28),
        ],
    ),
    version(
        32,
        &[6, 34, 60, 86, 112, 138],
        [
            blocks(30, 17, 115, 0),
            blocks(28, 10, 46, 23),
            blocks(30, 10, 24, 35),
            blocks(30, 19, 15, 35),
        ],
    ),
    version(
        33,
        &[6, 30, 58, 86, 114, 142],
        [
            blocks(30, 17, 115, 1),
            blocks(28, 14, 46, 21),
            blocks(30, 29, 24, 19),
            blocks(30, 11, 15, 46),
        ],
    ),
    version(
        34,
        &[6, 34, 62, 90, 118, 146],
        [
            blocks(30, 13, 115, 6),
            blocks(28, 14, 46, 23),
            blocks(30, 44, 24, 7),
            blocks(30, 59, 16, 1),
        ],
    ),
    version(
        35,
        &[6, 30, 54, 78, 102, 126, 150],
        [
            blocks(30, 12, 121, 7),
            blocks(28, 12, 47, 26),
            blocks(30, 39, 24, 14),
            blocks(30, 22, 15, 41),
        ],
    ),
    version(
        36,
        &[6, 24, 50, 76, 102, 128, 154],
        [
            blocks(30, 6, 121, 14),
            blocks(28, 6, 47, 34),
            blocks(30, 46, 24, 10),
            blocks(30, 2, 15, 64),
        ],
    ),
    version(
        37,
        &[6, 28, 54, 80, 106, 132, 158],
        [
            blocks(30, 17, 122, 4),
            blocks(28, 29, 46, 14),
            blocks(30, 49, 24, 10),
            blocks(30, 24, 15, 46),
        ],
    ),
    version(
        38,
        &[6, 32, 58, 84, 110, 136, 162],
        [
            blocks(30, 4, 122, 18),
            blocks(28, 13, 46, 32),
            blocks(30, 48, 24, 14),
            blocks(30, 42, 15, 32),
        ],
    ),
    version(
        39,
        &[6, 26, 54, 82, 110, 138, 166],
        [
            blocks(30, 20, 117, 4),
            blocks(28, 40, 47, 7),
            blocks(30, 43, 24, 22),
            blocks(30, 10, 15, 67),
        ],
    ),
    version(
        40,
        &[6, 30, 58, 86, 114, 142, 170],
        [
            blocks(30, 19, 118, 6),
            blocks(28, 18, 47, 31),
            blocks(30, 34, 24, 34),
            blocks(30, 20, 15, 61),
        ],
    ),
];
