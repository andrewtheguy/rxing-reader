// /*
// * Copyright 2016 Nu-book Inc.
// * Copyright 2016 ZXing authors
// */
// // SPDX-License-Identifier: Apache-2.0

use anyhow::{Context, Result, ensure};

use crate::{
    Error,
    common::BitMatrix,
    qrcode::{FormatInformation, Version, VersionRef},
};

use crate::common::detect::append_bit;

/// Return the QR module bit, optionally reading from mirrored coordinates.
fn module_bit(bit_matrix: &BitMatrix, x: usize, y: usize, mirrored: bool) -> bool {
    if mirrored {
        bit_matrix.get(y, x)
    } else {
        bit_matrix.get(x, y)
    }
}

pub(crate) fn read_version(bit_matrix: &BitMatrix) -> Result<VersionRef> {
    let number = Version::number_from_matrix(bit_matrix).with_context(|| {
        Error::invalid_format(format!(
            "QR data is malformed: matrix size {}x{} is not a valid QR size",
            bit_matrix.width(),
            bit_matrix.height(),
        ))
    })?;

    Version::for_number(number).context("resolving QR version from matrix size")
}

pub(crate) fn read_format_information(bit_matrix: &BitMatrix) -> Result<FormatInformation> {
    // Read top-left format info bits
    let mut format_info_bits1: u16 = 0;
    for x in 0..6 {
        append_bit(&mut format_info_bits1, module_bit(bit_matrix, x, 8, false));
    }
    // .. and skip a bit in the timing pattern ...
    append_bit(&mut format_info_bits1, module_bit(bit_matrix, 7, 8, false));
    append_bit(&mut format_info_bits1, module_bit(bit_matrix, 8, 8, false));
    append_bit(&mut format_info_bits1, module_bit(bit_matrix, 8, 7, false));
    // .. and skip a bit in the timing pattern ...
    for y in (0..=5).rev() {
        append_bit(&mut format_info_bits1, module_bit(bit_matrix, 8, y, false));
    }

    // Read the top-right/bottom-left pattern including the 'Dark Module' from the bottom-left
    // part that has to be considered separately when looking for mirrored symbols.
    // See also FormatInformation::decode_qr
    let dimension = bit_matrix.height();
    let mut format_info_bits2: u16 = 0;
    for y in ((dimension - 8)..=(dimension - 1)).rev() {
        append_bit(&mut format_info_bits2, module_bit(bit_matrix, 8, y, false));
    }
    for x in (dimension - 8)..dimension {
        append_bit(&mut format_info_bits2, module_bit(bit_matrix, x, 8, false));
    }

    FormatInformation::decode_qr(format_info_bits1, format_info_bits2)
}

pub(crate) fn read_codewords(
    bit_matrix: &BitMatrix,
    version: VersionRef,
    format_info: &FormatInformation,
) -> Result<Vec<u8>> {
    let function_pattern: BitMatrix = version
        .build_function_pattern()
        .context("building QR function pattern before reading codewords")?;

    let mut result: Vec<u8> = Vec::with_capacity(version.total_codewords());
    let mut current_byte: u8 = 0;
    let mut reading_up = true;
    let mut bits_read: usize = 0;
    let dimension = bit_matrix.height();
    // Read columns in pairs, from right to left
    let mut right_column = dimension - 1;
    while right_column > 0 {
        // Skip whole column with vertical timing pattern.
        if right_column == 6 {
            right_column -= 1;
        }
        // Read alternatingly from bottom to top then top to bottom
        for row in 0..dimension {
            let y = if reading_up { dimension - 1 - row } else { row };
            for col in 0..2 {
                let x = right_column - col;
                // Ignore bits covered by the function pattern
                if !function_pattern.get(x, y) {
                    // Read a bit
                    append_bit(
                        &mut current_byte,
                        format_info.data_mask.is_masked(x, y)
                            != module_bit(bit_matrix, x, y, format_info.is_mirrored),
                    );
                    // If we've made a whole byte, save it off
                    bits_read += 1;
                    if bits_read.is_multiple_of(8) {
                        result.push(std::mem::take(&mut current_byte));
                    }
                }
            }
        }
        reading_up = !reading_up; // switch directions

        if right_column < 2 {
            break;
        }
        right_column -= 2;
    }
    let expected_codewords = version.total_codewords();
    let actual_codewords = result.len();
    ensure!(
        actual_codewords == expected_codewords,
        Error::invalid_format(format!(
            "QR data is malformed: expected {expected_codewords} codewords, found {actual_codewords}"
        ))
    );

    Ok(result)
}
