//! Layer III's Huffman codes (ISO/IEC 11172-3 Annex B, Table 3-B.7): the big-values tables 1 to 31 (pairs of
//! values, the larger ones with linbits) and the count1 tables A and B (quadruples of 0 and 1).
//!
//! Each pair table is given as its codewords and their lengths in a matrix indexed by `x * size + y`; a length here
//! counts the sign bits too (one per nonzero value), as the table's "hlen" plus the signs: the codeword alone is
//! `len - (x != 0) - (y != 0)` bits. A unit test checks every table is a complete prefix code (no codeword a prefix
//! of another, Kraft's sum exactly 1). At first use the codes are turned into lookup tables read a few bits at a
//! time.

use std::sync::OnceLock;

use crate::bits::BitReader;

/// A big-values table: its matrix's size, codes and lengths (with the sign bits counted).
struct PairTable {
    size: usize,
    codes: &'static [u16],
    lens: &'static [u8],
}

#[rustfmt::skip]
const T1_CODES: [u16; 4] = [1, 1, 1, 0];
#[rustfmt::skip]
const T1_LENS: [u8; 4] = [1, 4, 3, 5];

#[rustfmt::skip]
const T2_CODES: [u16; 9] = [1, 2, 1, 3, 1, 1, 3, 2, 0];
#[rustfmt::skip]
const T2_LENS: [u8; 9] = [1, 4, 7, 4, 5, 7, 6, 7, 8];

#[rustfmt::skip]
const T3_CODES: [u16; 9] = [3, 2, 1, 1, 1, 1, 3, 2, 0];
#[rustfmt::skip]
const T3_LENS: [u8; 9] = [2, 3, 7, 4, 4, 7, 6, 7, 8];

#[rustfmt::skip]
const T5_CODES: [u16; 16] = [1, 2, 6, 5, 3, 1, 4, 4, 7, 5, 7, 1, 6, 1, 1, 0];
#[rustfmt::skip]
const T5_LENS: [u8; 16] = [1, 4, 7, 8, 4, 5, 8, 9, 7, 8, 9, 10, 8, 8, 9, 10];

#[rustfmt::skip]
const T6_CODES: [u16; 16] = [7, 3, 5, 1, 6, 2, 3, 2, 5, 4, 4, 1, 3, 3, 2, 0];
#[rustfmt::skip]
const T6_LENS: [u8; 16] = [3, 4, 6, 8, 4, 4, 6, 7, 5, 6, 7, 8, 7, 7, 8, 9];

#[rustfmt::skip]
const T7_CODES: [u16; 36] = [
    1, 2, 10, 19, 16, 10,
    3, 3, 7, 10, 5, 3,
    11, 4, 13, 17, 8, 4,
    12, 11, 18, 15, 11, 2,
    7, 6, 9, 14, 3, 1,
    6, 4, 5, 3, 2, 0,
];
#[rustfmt::skip]
const T7_LENS: [u8; 36] = [
    1, 4, 7, 9, 9, 10,
    4, 6, 8, 9, 9, 10,
    7, 7, 9, 10, 10, 11,
    8, 9, 10, 11, 11, 11,
    8, 9, 10, 11, 11, 12,
    9, 10, 11, 12, 12, 12,
];

#[rustfmt::skip]
const T8_CODES: [u16; 36] = [
    3, 4, 6, 18, 12, 5,
    5, 1, 2, 16, 9, 3,
    7, 3, 5, 14, 7, 3,
    19, 17, 15, 13, 10, 4,
    13, 5, 8, 11, 5, 1,
    12, 4, 4, 1, 1, 0,
];
#[rustfmt::skip]
const T8_LENS: [u8; 36] = [
    2, 4, 7, 9, 9, 10,
    4, 4, 6, 10, 10, 10,
    7, 6, 8, 10, 10, 11,
    9, 10, 10, 11, 11, 12,
    9, 9, 10, 11, 12, 12,
    10, 10, 11, 11, 13, 13,
];

#[rustfmt::skip]
const T9_CODES: [u16; 36] = [
    7, 5, 9, 14, 15, 7,
    6, 4, 5, 5, 6, 7,
    7, 6, 8, 8, 8, 5,
    15, 6, 9, 10, 5, 1,
    11, 7, 9, 6, 4, 1,
    14, 4, 6, 2, 6, 0,
];
#[rustfmt::skip]
const T9_LENS: [u8; 36] = [
    3, 4, 6, 7, 9, 10,
    4, 5, 6, 7, 8, 10,
    5, 6, 7, 8, 9, 10,
    7, 7, 8, 9, 9, 10,
    8, 8, 9, 9, 10, 11,
    9, 9, 10, 10, 11, 11,
];

#[rustfmt::skip]
const T10_CODES: [u16; 64] = [
    1, 2, 10, 23, 35, 30, 12, 17,
    3, 3, 8, 12, 18, 21, 12, 7,
    11, 9, 15, 21, 32, 40, 19, 6,
    14, 13, 22, 34, 46, 23, 18, 7,
    20, 19, 33, 47, 27, 22, 9, 3,
    31, 22, 41, 26, 21, 20, 5, 3,
    14, 13, 10, 11, 16, 6, 5, 1,
    9, 8, 7, 8, 4, 4, 2, 0,
];
#[rustfmt::skip]
const T10_LENS: [u8; 64] = [
    1, 4, 7, 9, 10, 10, 10, 11,
    4, 6, 8, 9, 10, 11, 10, 10,
    7, 8, 9, 10, 11, 12, 11, 11,
    8, 9, 10, 11, 12, 12, 11, 12,
    9, 10, 11, 12, 12, 12, 12, 12,
    10, 11, 12, 12, 13, 13, 12, 13,
    9, 10, 11, 12, 12, 12, 13, 13,
    10, 10, 11, 12, 12, 13, 13, 13,
];

#[rustfmt::skip]
const T11_CODES: [u16; 64] = [
    3, 4, 10, 24, 34, 33, 21, 15,
    5, 3, 4, 10, 32, 17, 11, 10,
    11, 7, 13, 18, 30, 31, 20, 5,
    25, 11, 19, 59, 27, 18, 12, 5,
    35, 33, 31, 58, 30, 16, 7, 5,
    28, 26, 32, 19, 17, 15, 8, 14,
    14, 12, 9, 13, 14, 9, 4, 1,
    11, 4, 6, 6, 6, 3, 2, 0,
];
#[rustfmt::skip]
const T11_LENS: [u8; 64] = [
    2, 4, 6, 8, 9, 10, 9, 10,
    4, 5, 6, 8, 10, 10, 9, 10,
    6, 7, 8, 9, 10, 11, 10, 10,
    8, 8, 9, 11, 10, 12, 10, 11,
    9, 10, 10, 11, 11, 12, 11, 12,
    9, 10, 11, 12, 12, 13, 12, 13,
    9, 9, 9, 10, 11, 12, 12, 12,
    9, 9, 10, 11, 12, 12, 12, 12,
];

#[rustfmt::skip]
const T12_CODES: [u16; 64] = [
    9, 6, 16, 33, 41, 39, 38, 26,
    7, 5, 6, 9, 23, 16, 26, 11,
    17, 7, 11, 14, 21, 30, 10, 7,
    17, 10, 15, 12, 18, 28, 14, 5,
    32, 13, 22, 19, 18, 16, 9, 5,
    40, 17, 31, 29, 17, 13, 4, 2,
    27, 12, 11, 15, 10, 7, 4, 1,
    27, 12, 8, 12, 6, 3, 1, 0,
];
#[rustfmt::skip]
const T12_LENS: [u8; 64] = [
    4, 4, 6, 8, 9, 10, 10, 10,
    4, 5, 6, 7, 9, 9, 10, 10,
    6, 6, 7, 8, 9, 10, 9, 10,
    7, 7, 8, 8, 9, 10, 10, 10,
    8, 8, 9, 9, 10, 10, 10, 11,
    9, 9, 10, 10, 10, 11, 10, 11,
    9, 9, 9, 10, 10, 11, 11, 12,
    10, 10, 10, 11, 11, 11, 11, 12,
];

#[rustfmt::skip]
const T13_CODES: [u16; 256] = [
    1, 5, 14, 21, 34, 51, 46, 71, 42, 52, 68, 52, 67, 44, 43, 19,
    3, 4, 12, 19, 31, 26, 44, 33, 31, 24, 32, 24, 31, 35, 22, 14,
    15, 13, 23, 36, 59, 49, 77, 65, 29, 40, 30, 40, 27, 33, 42, 16,
    22, 20, 37, 61, 56, 79, 73, 64, 43, 76, 56, 37, 26, 31, 25, 14,
    35, 16, 60, 57, 97, 75, 114, 91, 54, 73, 55, 41, 48, 53, 23, 24,
    58, 27, 50, 96, 76, 70, 93, 84, 77, 58, 79, 29, 74, 49, 41, 17,
    47, 45, 78, 74, 115, 94, 90, 79, 69, 83, 71, 50, 59, 38, 36, 15,
    72, 34, 56, 95, 92, 85, 91, 90, 86, 73, 77, 65, 51, 44, 43, 42,
    43, 20, 30, 44, 55, 78, 72, 87, 78, 61, 46, 54, 37, 30, 20, 16,
    53, 25, 41, 37, 44, 59, 54, 81, 66, 76, 57, 54, 37, 18, 39, 11,
    35, 33, 31, 57, 42, 82, 72, 80, 47, 58, 55, 21, 22, 26, 38, 22,
    53, 25, 23, 38, 70, 60, 51, 36, 55, 26, 34, 23, 27, 14, 9, 7,
    34, 32, 28, 39, 49, 75, 30, 52, 48, 40, 52, 28, 18, 17, 9, 5,
    45, 21, 34, 64, 56, 50, 49, 45, 31, 19, 12, 15, 10, 7, 6, 3,
    48, 23, 20, 39, 36, 35, 53, 21, 16, 23, 13, 10, 6, 1, 4, 2,
    16, 15, 17, 27, 25, 20, 29, 11, 17, 12, 16, 8, 1, 1, 0, 1,
];
#[rustfmt::skip]
const T13_LENS: [u8; 256] = [
    1, 5, 7, 8, 9, 10, 10, 11, 10, 11, 12, 12, 13, 13, 14, 14,
    4, 6, 8, 9, 10, 10, 11, 11, 11, 11, 12, 12, 13, 14, 14, 14,
    7, 8, 9, 10, 11, 11, 12, 12, 11, 12, 12, 13, 13, 14, 15, 15,
    8, 9, 10, 11, 11, 12, 12, 12, 12, 13, 13, 13, 13, 14, 15, 15,
    9, 9, 11, 11, 12, 12, 13, 13, 12, 13, 13, 14, 14, 15, 15, 16,
    10, 10, 11, 12, 12, 12, 13, 13, 13, 13, 14, 13, 15, 15, 16, 16,
    10, 11, 12, 12, 13, 13, 13, 13, 13, 14, 14, 14, 15, 15, 16, 16,
    11, 11, 12, 13, 13, 13, 14, 14, 14, 14, 15, 15, 15, 16, 18, 18,
    10, 10, 11, 12, 12, 13, 13, 14, 14, 14, 14, 15, 15, 16, 17, 17,
    11, 11, 12, 12, 13, 13, 13, 15, 14, 15, 15, 16, 16, 16, 18, 17,
    11, 12, 12, 13, 13, 14, 14, 15, 14, 15, 16, 15, 16, 17, 18, 19,
    12, 12, 12, 13, 14, 14, 14, 14, 15, 15, 15, 16, 17, 17, 17, 18,
    12, 13, 13, 14, 14, 15, 14, 15, 16, 16, 17, 17, 17, 18, 18, 18,
    13, 13, 14, 15, 15, 15, 16, 16, 16, 16, 16, 17, 18, 17, 18, 18,
    14, 14, 14, 15, 15, 15, 17, 16, 16, 19, 17, 17, 17, 19, 18, 18,
    13, 14, 15, 16, 16, 16, 17, 16, 17, 17, 18, 18, 21, 20, 21, 18,
];

#[rustfmt::skip]
const T15_CODES: [u16; 256] = [
    7, 12, 18, 53, 47, 76, 124, 108, 89, 123, 108, 119, 107, 81, 122, 63,
    13, 5, 16, 27, 46, 36, 61, 51, 42, 70, 52, 83, 65, 41, 59, 36,
    19, 17, 15, 24, 41, 34, 59, 48, 40, 64, 50, 78, 62, 80, 56, 33,
    29, 28, 25, 43, 39, 63, 55, 93, 76, 59, 93, 72, 54, 75, 50, 29,
    52, 22, 42, 40, 67, 57, 95, 79, 72, 57, 89, 69, 49, 66, 46, 27,
    77, 37, 35, 66, 58, 52, 91, 74, 62, 48, 79, 63, 90, 62, 40, 38,
    125, 32, 60, 56, 50, 92, 78, 65, 55, 87, 71, 51, 73, 51, 70, 30,
    109, 53, 49, 94, 88, 75, 66, 122, 91, 73, 56, 42, 64, 44, 21, 25,
    90, 43, 41, 77, 73, 63, 56, 92, 77, 66, 47, 67, 48, 53, 36, 20,
    71, 34, 67, 60, 58, 49, 88, 76, 67, 106, 71, 54, 38, 39, 23, 15,
    109, 53, 51, 47, 90, 82, 58, 57, 48, 72, 57, 41, 23, 27, 62, 9,
    86, 42, 40, 37, 70, 64, 52, 43, 70, 55, 42, 25, 29, 18, 11, 11,
    118, 68, 30, 55, 50, 46, 74, 65, 49, 39, 24, 16, 22, 13, 14, 7,
    91, 44, 39, 38, 34, 63, 52, 45, 31, 52, 28, 19, 14, 8, 9, 3,
    123, 60, 58, 53, 47, 43, 32, 22, 37, 24, 17, 12, 15, 10, 2, 1,
    71, 37, 34, 30, 28, 20, 17, 26, 21, 16, 10, 6, 8, 6, 2, 0,
];
#[rustfmt::skip]
const T15_LENS: [u8; 256] = [
    3, 5, 6, 8, 8, 9, 10, 10, 10, 11, 11, 12, 12, 12, 13, 14,
    5, 5, 7, 8, 9, 9, 10, 10, 10, 11, 11, 12, 12, 12, 13, 13,
    6, 7, 7, 8, 9, 9, 10, 10, 10, 11, 11, 12, 12, 13, 13, 13,
    7, 8, 8, 9, 9, 10, 10, 11, 11, 11, 12, 12, 12, 13, 13, 13,
    8, 8, 9, 9, 10, 10, 11, 11, 11, 11, 12, 12, 12, 13, 13, 13,
    9, 9, 9, 10, 10, 10, 11, 11, 11, 11, 12, 12, 13, 13, 13, 14,
    10, 9, 10, 10, 10, 11, 11, 11, 11, 12, 12, 12, 13, 13, 14, 14,
    10, 10, 10, 11, 11, 11, 11, 12, 12, 12, 12, 12, 13, 13, 13, 14,
    10, 10, 10, 11, 11, 11, 11, 12, 12, 12, 12, 13, 13, 14, 14, 14,
    10, 10, 11, 11, 11, 11, 12, 12, 12, 13, 13, 13, 13, 14, 14, 14,
    11, 11, 11, 11, 12, 12, 12, 12, 12, 13, 13, 13, 13, 14, 15, 14,
    11, 11, 11, 11, 12, 12, 12, 12, 13, 13, 13, 13, 14, 14, 14, 15,
    12, 12, 11, 12, 12, 12, 13, 13, 13, 13, 13, 13, 14, 14, 15, 15,
    12, 12, 12, 12, 12, 13, 13, 13, 13, 14, 14, 14, 14, 14, 15, 15,
    13, 13, 13, 13, 13, 13, 13, 13, 14, 14, 14, 14, 15, 15, 14, 15,
    13, 13, 13, 13, 13, 13, 13, 14, 14, 14, 14, 14, 15, 15, 15, 15,
];

#[rustfmt::skip]
const T16_CODES: [u16; 256] = [
    1, 5, 14, 44, 74, 63, 110, 93, 172, 149, 138, 242, 225, 195, 376, 17,
    3, 4, 12, 20, 35, 62, 53, 47, 83, 75, 68, 119, 201, 107, 207, 9,
    15, 13, 23, 38, 67, 58, 103, 90, 161, 72, 127, 117, 110, 209, 206, 16,
    45, 21, 39, 69, 64, 114, 99, 87, 158, 140, 252, 212, 199, 387, 365, 26,
    75, 36, 68, 65, 115, 101, 179, 164, 155, 264, 246, 226, 395, 382, 362, 9,
    66, 30, 59, 56, 102, 185, 173, 265, 142, 253, 232, 400, 388, 378, 445, 16,
    111, 54, 52, 100, 184, 178, 160, 133, 257, 244, 228, 217, 385, 366, 715, 10,
    98, 48, 91, 88, 165, 157, 148, 261, 248, 407, 397, 372, 380, 889, 884, 8,
    85, 84, 81, 159, 156, 143, 260, 249, 427, 401, 392, 383, 727, 713, 708, 7,
    154, 76, 73, 141, 131, 256, 245, 426, 406, 394, 384, 735, 359, 710, 352, 11,
    139, 129, 67, 125, 247, 233, 229, 219, 393, 743, 737, 720, 885, 882, 439, 4,
    243, 120, 118, 115, 227, 223, 396, 746, 742, 736, 721, 712, 706, 223, 436, 6,
    202, 224, 222, 218, 216, 389, 386, 381, 364, 888, 443, 707, 440, 437, 1728, 4,
    747, 211, 210, 208, 370, 379, 734, 723, 714, 1735, 883, 877, 876, 3459, 865, 2,
    377, 369, 102, 187, 726, 722, 358, 711, 709, 866, 1734, 871, 3458, 870, 434, 0,
    12, 10, 7, 11, 10, 17, 11, 9, 13, 12, 10, 7, 5, 3, 1, 3,
];
#[rustfmt::skip]
const T16_LENS: [u8; 256] = [
    1, 5, 7, 9, 10, 10, 11, 11, 12, 12, 12, 13, 13, 13, 14, 10,
    4, 6, 8, 9, 10, 11, 11, 11, 12, 12, 12, 13, 14, 13, 14, 10,
    7, 8, 9, 10, 11, 11, 12, 12, 13, 12, 13, 13, 13, 14, 14, 11,
    9, 9, 10, 11, 11, 12, 12, 12, 13, 13, 14, 14, 14, 15, 15, 12,
    10, 10, 11, 11, 12, 12, 13, 13, 13, 14, 14, 14, 15, 15, 15, 11,
    10, 10, 11, 11, 12, 13, 13, 14, 13, 14, 14, 15, 15, 15, 16, 12,
    11, 11, 11, 12, 13, 13, 13, 13, 14, 14, 14, 14, 15, 15, 16, 12,
    11, 11, 12, 12, 13, 13, 13, 14, 14, 15, 15, 15, 15, 17, 17, 12,
    11, 12, 12, 13, 13, 13, 14, 14, 15, 15, 15, 15, 16, 16, 16, 12,
    12, 12, 12, 13, 13, 14, 14, 15, 15, 15, 15, 16, 15, 16, 15, 13,
    12, 13, 12, 13, 14, 14, 14, 14, 15, 16, 16, 16, 17, 17, 16, 12,
    13, 13, 13, 13, 14, 14, 15, 16, 16, 16, 16, 16, 16, 15, 16, 13,
    13, 14, 14, 14, 14, 15, 15, 15, 15, 17, 16, 16, 16, 16, 18, 13,
    15, 14, 14, 14, 15, 15, 16, 16, 16, 18, 17, 17, 17, 19, 17, 13,
    14, 15, 13, 14, 16, 16, 15, 16, 16, 17, 18, 17, 19, 17, 16, 13,
    10, 10, 10, 11, 11, 12, 12, 12, 13, 13, 13, 13, 13, 13, 13, 10,
];

#[rustfmt::skip]
const T24_CODES: [u16; 256] = [
    15, 13, 46, 80, 146, 262, 248, 434, 426, 669, 653, 649, 621, 517, 1032, 88,
    14, 12, 21, 38, 71, 130, 122, 216, 209, 198, 327, 345, 319, 297, 279, 42,
    47, 22, 41, 74, 68, 128, 120, 221, 207, 194, 182, 340, 315, 295, 541, 18,
    81, 39, 75, 70, 134, 125, 116, 220, 204, 190, 178, 325, 311, 293, 271, 16,
    147, 72, 69, 135, 127, 118, 112, 210, 200, 188, 352, 323, 306, 285, 540, 14,
    263, 66, 129, 126, 119, 114, 214, 202, 192, 180, 341, 317, 301, 281, 262, 12,
    249, 123, 121, 117, 113, 215, 206, 195, 185, 347, 330, 308, 291, 272, 520, 10,
    435, 115, 111, 109, 211, 203, 196, 187, 353, 332, 313, 298, 283, 531, 381, 17,
    427, 212, 208, 205, 201, 193, 186, 177, 169, 320, 303, 286, 268, 514, 377, 16,
    335, 199, 197, 191, 189, 181, 174, 333, 321, 305, 289, 275, 521, 379, 371, 11,
    668, 184, 183, 179, 175, 344, 331, 314, 304, 290, 277, 530, 383, 373, 366, 10,
    652, 346, 171, 168, 164, 318, 309, 299, 287, 276, 263, 513, 375, 368, 362, 6,
    648, 322, 316, 312, 307, 302, 292, 284, 269, 261, 512, 376, 370, 364, 359, 4,
    620, 300, 296, 294, 288, 282, 273, 266, 515, 380, 374, 369, 365, 361, 357, 2,
    1033, 280, 278, 274, 267, 264, 259, 382, 378, 372, 367, 363, 360, 358, 356, 0,
    43, 20, 19, 17, 15, 13, 11, 9, 7, 6, 4, 7, 5, 3, 1, 3,
];
#[rustfmt::skip]
const T24_LENS: [u8; 256] = [
    4, 5, 7, 8, 9, 10, 10, 11, 11, 12, 12, 12, 12, 12, 13, 10,
    5, 6, 7, 8, 9, 10, 10, 11, 11, 11, 12, 12, 12, 12, 12, 10,
    7, 7, 8, 9, 9, 10, 10, 11, 11, 11, 11, 12, 12, 12, 13, 9,
    8, 8, 9, 9, 10, 10, 10, 11, 11, 11, 11, 12, 12, 12, 12, 9,
    9, 9, 9, 10, 10, 10, 10, 11, 11, 11, 12, 12, 12, 12, 13, 9,
    10, 9, 10, 10, 10, 10, 11, 11, 11, 11, 12, 12, 12, 12, 12, 9,
    10, 10, 10, 10, 10, 11, 11, 11, 11, 12, 12, 12, 12, 12, 13, 9,
    11, 10, 10, 10, 11, 11, 11, 11, 12, 12, 12, 12, 12, 13, 13, 10,
    11, 11, 11, 11, 11, 11, 11, 11, 11, 12, 12, 12, 12, 13, 13, 10,
    11, 11, 11, 11, 11, 11, 11, 12, 12, 12, 12, 12, 13, 13, 13, 10,
    12, 11, 11, 11, 11, 12, 12, 12, 12, 12, 12, 13, 13, 13, 13, 10,
    12, 12, 11, 11, 11, 12, 12, 12, 12, 12, 12, 13, 13, 13, 13, 10,
    12, 12, 12, 12, 12, 12, 12, 12, 12, 12, 13, 13, 13, 13, 13, 10,
    12, 12, 12, 12, 12, 12, 12, 12, 13, 13, 13, 13, 13, 13, 13, 10,
    13, 12, 12, 12, 12, 12, 12, 13, 13, 13, 13, 13, 13, 13, 13, 10,
    9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 10, 10, 10, 10, 6,
];

/// The pair tables by number (0 to 15; 4 and 14 are not used; 16 to 31 share 16's and 24's codes).
const PAIR_TABLES: [Option<PairTable>; 16] = [
    None,
    Some(PairTable { size: 2, codes: &T1_CODES, lens: &T1_LENS }),
    Some(PairTable { size: 3, codes: &T2_CODES, lens: &T2_LENS }),
    Some(PairTable { size: 3, codes: &T3_CODES, lens: &T3_LENS }),
    None,
    Some(PairTable { size: 4, codes: &T5_CODES, lens: &T5_LENS }),
    Some(PairTable { size: 4, codes: &T6_CODES, lens: &T6_LENS }),
    Some(PairTable { size: 6, codes: &T7_CODES, lens: &T7_LENS }),
    Some(PairTable { size: 6, codes: &T8_CODES, lens: &T8_LENS }),
    Some(PairTable { size: 6, codes: &T9_CODES, lens: &T9_LENS }),
    Some(PairTable { size: 8, codes: &T10_CODES, lens: &T10_LENS }),
    Some(PairTable { size: 8, codes: &T11_CODES, lens: &T11_LENS }),
    Some(PairTable { size: 8, codes: &T12_CODES, lens: &T12_LENS }),
    Some(PairTable { size: 16, codes: &T13_CODES, lens: &T13_LENS }),
    None,
    Some(PairTable { size: 16, codes: &T15_CODES, lens: &T15_LENS }),
];

const T16: PairTable = PairTable { size: 16, codes: &T16_CODES, lens: &T16_LENS };
const T24: PairTable = PairTable { size: 16, codes: &T24_CODES, lens: &T24_LENS };

/// Linbits of tables 16 to 23 and 24 to 31.
const LINBITS_16: [u8; 8] = [1, 2, 3, 4, 6, 8, 10, 13];
const LINBITS_24: [u8; 8] = [4, 5, 6, 7, 8, 9, 11, 13];

/// Count1 table A's codes and lengths, indexed by the quadruple `v w x y` as a 4-bit number.
const QUAD_A_CODES: [u16; 16] = [1, 5, 4, 5, 6, 5, 4, 4, 7, 3, 6, 0, 7, 2, 3, 1];
const QUAD_A_LENS: [u8; 16] = [1, 4, 4, 5, 4, 6, 5, 6, 4, 5, 5, 6, 5, 6, 6, 6];

/// How many bits the root lookup of every table reads.
const ROOT_BITS: u32 = 7;
/// An entry pointing to a subtable (otherwise the entry is a leaf).
const POINTER: u32 = 1 << 31;

/// A code turned into lookup tables: a leaf entry holds the value in its low 8 bits and the bits it takes (of
/// this level's read) in bits 8 to 12; a [`POINTER`] entry holds its subtable's start in bits 0 to 15 and the
/// bits that subtable reads in bits 16 to 20.
pub(crate) struct Lookup {
    entries: Vec<u32>,
}

impl Lookup {
    /// Builds the lookup of `(code, length, value)` triples (a prefix code).
    fn build(codes: &[(u32, u32, u8)]) -> Lookup {
        let mut entries = Vec::new();
        Self::level(&mut entries, codes, 0, ROOT_BITS);
        Lookup { entries }
    }

    /// Fills a table reading `bits` bits after `skip` already read, for the codes sharing that prefix.
    fn level(entries: &mut Vec<u32>, codes: &[(u32, u32, u8)], skip: u32, bits: u32) -> usize {
        let start = entries.len();
        entries.resize(start + (1 << bits), 0);
        for i in 0..1u32 << bits {
            // The codes starting with this index's bits (after the `skip` bits already read).
            let matching: Vec<(u32, u32, u8)> = codes
                .iter()
                .copied()
                .filter(|&(code, len, _)| {
                    let rest = len - skip;
                    if rest <= bits {
                        (code & ((1 << rest) - 1)) == i >> (bits - rest)
                    } else {
                        (code >> (rest - bits)) & ((1 << bits) - 1) == i
                    }
                })
                .collect();
            let leaf = matching.iter().find(|&&(_, len, _)| len - skip <= bits);
            entries[start + i as usize] = if let Some(&(_, len, value)) = leaf {
                ((len - skip) << 8) | value as u32
            } else if matching.is_empty() {
                // Not a code (the tables are complete, but the decoder must not loop on damaged data):
                // a zero value taking the whole read.
                bits << 8
            } else {
                let longest = matching.iter().map(|&(_, len, _)| len - skip).max().unwrap_or(0);
                let sub_bits = (longest - bits).min(ROOT_BITS);
                let sub = Self::level(entries, &matching, skip + bits, sub_bits);
                POINTER | ((sub_bits) << 16) | sub as u32
            };
        }
        start
    }

    /// Reads one value.
    #[inline]
    fn read(&self, br: &mut BitReader) -> u8 {
        let mut bits = ROOT_BITS;
        let mut base = 0usize;
        loop {
            let e = self.entries.get(base + br.peek(bits) as usize).copied().unwrap_or(0);
            if e & POINTER == 0 {
                br.skip((e >> 8) & 31);
                return e as u8;
            }
            br.skip(bits);
            bits = (e >> 16) & 31;
            base = (e & 0xffff) as usize;
        }
    }
}

/// Every table's lookup.
pub(crate) struct Tables {
    pairs: Vec<Option<Lookup>>,
    t16: Lookup,
    t24: Lookup,
    quad_a: Lookup,
}

/// The codes of a pair table without the sign bits.
fn pair_codes(t: &PairTable) -> Vec<(u32, u32, u8)> {
    (0..t.size * t.size)
        .map(|i| {
            let (x, y) = (i / t.size, i % t.size);
            let len = t.lens[i] as u32 - (x != 0) as u32 - (y != 0) as u32;
            (t.codes[i] as u32, len, ((x << 4) | y) as u8)
        })
        .collect()
}

impl Tables {
    /// The tables (built at first use).
    pub(crate) fn get() -> &'static Tables {
        static TABLES: OnceLock<Tables> = OnceLock::new();
        TABLES.get_or_init(|| Tables {
            pairs: PAIR_TABLES.iter().map(|t| t.as_ref().map(|t| Lookup::build(&pair_codes(t)))).collect(),
            t16: Lookup::build(&pair_codes(&T16)),
            t24: Lookup::build(&pair_codes(&T24)),
            quad_a: Lookup::build(
                &(0..16).map(|i| (QUAD_A_CODES[i] as u32, QUAD_A_LENS[i] as u32, i as u8)).collect::<Vec<_>>(),
            ),
        })
    }

    /// Big-values table `n`'s lookup and linbits; `None` for tables 0, 4 and 14 (0 codes nothing; 4 and 14
    /// don't exist).
    #[inline]
    pub(crate) fn pair(&self, n: u8) -> Option<(&Lookup, u32)> {
        match n {
            0..=15 => self.pairs[n as usize].as_ref().map(|l| (l, 0)),
            16..=23 => Some((&self.t16, LINBITS_16[n as usize - 16] as u32)),
            24..=31 => Some((&self.t24, LINBITS_24[n as usize - 24] as u32)),
            _ => None,
        }
    }

    /// Reads one pair `(x, y)` (each 0 to 15, before linbits and signs).
    #[inline]
    pub(crate) fn read_pair(lookup: &Lookup, br: &mut BitReader) -> (u32, u32) {
        let v = lookup.read(br);
        ((v >> 4) as u32, (v & 15) as u32)
    }

    /// Reads one count1 quadruple as `v w x y` (bit 3 is `v`), with table A or B.
    #[inline]
    pub(crate) fn read_quad(&self, table_b: bool, br: &mut BitReader) -> u32 {
        if table_b { 15 - br.read(4) } else { self.quad_a.read(br) as u32 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that a code is a complete prefix code: no codeword is a prefix of another and Kraft's sum is 1.
    fn check(name: &str, codes: &[(u32, u32, u8)]) {
        let mut kraft = 0f64;
        for (i, &(c1, l1, _)) in codes.iter().enumerate() {
            assert!((1..=19).contains(&l1), "{name}: length {l1} of entry {i}");
            assert!(c1 < 1 << l1, "{name}: code {c1} longer than {l1} bits (entry {i})");
            kraft += 0.5f64.powi(l1 as i32);
            for (j, &(c2, l2, _)) in codes.iter().enumerate() {
                if i != j && l1 <= l2 {
                    assert!(c2 >> (l2 - l1) != c1, "{name}: entry {i} is a prefix of entry {j}");
                }
            }
        }
        assert!((kraft - 1.0).abs() < 1e-12, "{name}: Kraft's sum is {kraft}");
    }

    #[test]
    fn tables_are_complete_prefix_codes() {
        for (n, t) in PAIR_TABLES.iter().enumerate() {
            if let Some(t) = t {
                check(&format!("table {n}"), &pair_codes(t));
            }
        }
        check("table 16", &pair_codes(&T16));
        check("table 24", &pair_codes(&T24));
        check(
            "count1 table A",
            &(0..16).map(|i| (QUAD_A_CODES[i] as u32, QUAD_A_LENS[i] as u32, i as u8)).collect::<Vec<_>>(),
        );
    }
}
