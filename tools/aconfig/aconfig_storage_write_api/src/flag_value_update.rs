/*
 * Copyright (C) 2024 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

//! flag value update module defines the flag value file write to mapped bytes

use aconfig_storage_file::{AconfigStorageError, FlagValueHeader, MAX_SUPPORTED_FILE_VERSION};
use anyhow::anyhow;

/// Set flag value
pub fn update_boolean_flag_value(
    buf: &mut [u8],
    flag_index: u32,
    flag_value: bool,
) -> Result<usize, AconfigStorageError> {
    let interpreted_header = FlagValueHeader::from_bytes(buf)?;
    if interpreted_header.version > MAX_SUPPORTED_FILE_VERSION {
        return Err(AconfigStorageError::HigherStorageFileVersion(anyhow!(
            "Cannot write to storage file with a higher version of {} with lib version {}",
            interpreted_header.version,
            MAX_SUPPORTED_FILE_VERSION
        )));
    }

    // get byte offset to the flag; the header is untrusted input, so check
    // against the real buffer length as well as the header's file size.
    let head = interpreted_header
        .boolean_value_offset
        .checked_add(flag_index)
        .map(|offset| offset as usize)
        .filter(|&offset| offset < interpreted_header.file_size as usize && offset < buf.len())
        .ok_or_else(|| {
            AconfigStorageError::InvalidStorageFileOffset(anyhow!(
                "Flag value offset goes beyond the end of the file."
            ))
        })?;

    buf[head] = u8::from(flag_value).to_le_bytes()[0];
    Ok(head)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aconfig_storage_file::{test_utils::create_test_flag_value_list, DEFAULT_FILE_VERSION};

    #[test]
    // this test point locks down flag value update
    fn test_boolean_flag_value_update() {
        let flag_value_list = create_test_flag_value_list(DEFAULT_FILE_VERSION);
        let value_offset = flag_value_list.header.boolean_value_offset;
        let mut content = flag_value_list.into_bytes();
        let true_byte = u8::from(true).to_le_bytes()[0];
        let false_byte = u8::from(false).to_le_bytes()[0];

        for i in 0..flag_value_list.header.num_flags {
            let offset = (value_offset + i) as usize;
            update_boolean_flag_value(&mut content, i, true).unwrap();
            assert_eq!(content[offset], true_byte);
            update_boolean_flag_value(&mut content, i, false).unwrap();
            assert_eq!(content[offset], false_byte);
        }
    }

    #[test]
    // this test point locks down update beyond the end of boolean section
    fn test_boolean_out_of_range() {
        let mut flag_value_list = create_test_flag_value_list(DEFAULT_FILE_VERSION).into_bytes();
        let error = update_boolean_flag_value(&mut flag_value_list[..], 8, true).unwrap_err();
        assert_eq!(
            format!("{:?}", error),
            "InvalidStorageFileOffset(Flag value offset goes beyond the end of the file.)"
        );
    }

    #[test]
    // a truncated file is an error, not a panic, and leaves the buffer unchanged
    fn test_truncated_file_errors() {
        let value_list = create_test_flag_value_list(DEFAULT_FILE_VERSION);
        let last_flag = value_list.header.num_flags - 1;
        let flag_value_list = value_list.into_bytes();
        for len in 0..flag_value_list.len() {
            let mut truncated = flag_value_list[..len].to_vec();
            assert!(update_boolean_flag_value(&mut truncated, last_flag, true).is_err());
            assert_eq!(truncated, &flag_value_list[..len]);
        }
    }

    #[test]
    // the header's file_size is not trusted over the real buffer length
    fn test_file_size_larger_than_buffer_errors() {
        let mut value_list = create_test_flag_value_list(DEFAULT_FILE_VERSION);
        value_list.header.file_size = u32::MAX;
        let mut flag_value_list = value_list.into_bytes();
        let error = update_boolean_flag_value(&mut flag_value_list, 1_000_000, true).unwrap_err();
        assert_eq!(
            format!("{:?}", error),
            "InvalidStorageFileOffset(Flag value offset goes beyond the end of the file.)"
        );
        // offset + index overflowing u32 is an error too
        assert!(update_boolean_flag_value(&mut flag_value_list, u32::MAX, true).is_err());
    }

    #[test]
    // this test point locks down query error when file has a higher version
    fn test_higher_version_storage_file() {
        let mut value_list = create_test_flag_value_list(DEFAULT_FILE_VERSION);
        value_list.header.version = MAX_SUPPORTED_FILE_VERSION + 1;
        let mut flag_value = value_list.into_bytes();
        let error = update_boolean_flag_value(&mut flag_value[..], 4, true).unwrap_err();
        assert_eq!(
            format!("{:?}", error),
            format!(
                "HigherStorageFileVersion(Cannot write to storage file with a higher version of {} with lib version {})",
                MAX_SUPPORTED_FILE_VERSION + 1,
                MAX_SUPPORTED_FILE_VERSION
            )
        );
    }
}
