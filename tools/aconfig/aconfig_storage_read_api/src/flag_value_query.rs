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

//! flag value query module defines the flag value file read from mapped bytes

use crate::AconfigStorageError;
use aconfig_storage_file::{
    flag_value::FlagValueHeader, read_u8_from_bytes, MAX_SUPPORTED_FILE_VERSION,
};
use anyhow::anyhow;

/// Query flag value
pub fn find_boolean_flag_value(buf: &[u8], flag_index: u32) -> Result<bool, AconfigStorageError> {
    let interpreted_header = FlagValueHeader::from_bytes(buf)?;
    if interpreted_header.version > MAX_SUPPORTED_FILE_VERSION {
        return Err(AconfigStorageError::HigherStorageFileVersion(anyhow!(
            "Cannot read storage file with a higher version of {} with lib version {}",
            interpreted_header.version,
            MAX_SUPPORTED_FILE_VERSION
        )));
    }

    // Find byte offset to the flag value, each boolean flag cost one byte to store.
    // Check against the real buffer length as well as the header's file size:
    // the header is untrusted input.
    let mut head = interpreted_header
        .boolean_value_offset
        .checked_add(flag_index)
        .map(|offset| offset as usize)
        .filter(|&offset| offset < interpreted_header.file_size as usize && offset < buf.len())
        .ok_or_else(|| {
            AconfigStorageError::InvalidStorageFileOffset(anyhow!(
                "Flag value offset goes beyond the end of the file."
            ))
        })?;

    let val = read_u8_from_bytes(buf, &mut head)?;
    Ok(val == 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aconfig_storage_file::{test_utils::create_test_flag_value_list, DEFAULT_FILE_VERSION};

    #[test]
    // this test point locks down flag value query
    fn test_flag_value_query() {
        let flag_value_list = create_test_flag_value_list(DEFAULT_FILE_VERSION).into_bytes();
        let baseline: Vec<bool> = vec![false, true, true, false, true, true, true, true];
        for (offset, expected_value) in baseline.into_iter().enumerate() {
            let flag_value = find_boolean_flag_value(&flag_value_list[..], offset as u32).unwrap();
            assert_eq!(flag_value, expected_value);
        }
    }

    #[test]
    // this test point locks down query beyond the end of boolean section
    fn test_boolean_out_of_range() {
        let flag_value_list = create_test_flag_value_list(DEFAULT_FILE_VERSION).into_bytes();
        let error = find_boolean_flag_value(&flag_value_list[..], 8).unwrap_err();
        assert_eq!(
            format!("{:?}", error),
            "InvalidStorageFileOffset(Flag value offset goes beyond the end of the file.)"
        );
    }

    #[test]
    // a truncated file is an error, not a panic
    fn test_truncated_file_errors() {
        let value_list = create_test_flag_value_list(DEFAULT_FILE_VERSION);
        let last_flag = value_list.header.num_flags - 1;
        let flag_value_list = value_list.into_bytes();
        for len in 0..flag_value_list.len() {
            assert!(find_boolean_flag_value(&flag_value_list[..len], last_flag).is_err());
        }
    }

    #[test]
    // the header's file_size is not trusted over the real buffer length
    fn test_file_size_larger_than_buffer_errors() {
        let mut value_list = create_test_flag_value_list(DEFAULT_FILE_VERSION);
        value_list.header.file_size = u32::MAX;
        let flag_value_list = value_list.into_bytes();
        let error = find_boolean_flag_value(&flag_value_list[..], 1_000_000).unwrap_err();
        assert_eq!(
            format!("{:?}", error),
            "InvalidStorageFileOffset(Flag value offset goes beyond the end of the file.)"
        );
        // offset + index overflowing u32 is an error too
        assert!(find_boolean_flag_value(&flag_value_list[..], u32::MAX).is_err());
    }

    #[test]
    // this test point locks down query error when file has a higher version
    fn test_higher_version_storage_file() {
        let mut value_list = create_test_flag_value_list(DEFAULT_FILE_VERSION);
        value_list.header.version = MAX_SUPPORTED_FILE_VERSION + 1;
        let flag_value = value_list.into_bytes();
        let error = find_boolean_flag_value(&flag_value[..], 4).unwrap_err();
        assert_eq!(
            format!("{:?}", error),
            format!(
                "HigherStorageFileVersion(Cannot read storage file with a higher version of {} with lib version {})",
                MAX_SUPPORTED_FILE_VERSION + 1,
                MAX_SUPPORTED_FILE_VERSION
            )
        );
    }
}
