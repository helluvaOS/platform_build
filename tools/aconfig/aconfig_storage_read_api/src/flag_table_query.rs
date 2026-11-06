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

//! flag table query module defines the flag table file read from mapped bytes

use crate::AconfigStorageError;
use aconfig_storage_file::{
    flag_table::FlagTableHeader, flag_table::FlagTableNode, read_u32_from_bytes, StoredFlagType,
    MAX_SUPPORTED_FILE_VERSION,
};
use anyhow::anyhow;

/// Flag table query return
#[derive(PartialEq, Debug)]
pub struct FlagReadContext {
    pub flag_type: StoredFlagType,
    pub flag_index: u16,
}

/// Query flag read context: flag type and within package flag index
pub fn find_flag_read_context(
    buf: &[u8],
    package_id: u32,
    flag: &str,
) -> Result<Option<FlagReadContext>, AconfigStorageError> {
    let interpreted_header = FlagTableHeader::from_bytes(buf)?;
    if interpreted_header.version > MAX_SUPPORTED_FILE_VERSION {
        return Err(AconfigStorageError::HigherStorageFileVersion(anyhow!(
            "Cannot read storage file with a higher version of {} with lib version {}",
            interpreted_header.version,
            MAX_SUPPORTED_FILE_VERSION
        )));
    }

    // The header is untrusted input: it may be truncated, corrupted, or claim
    // a larger file than was mapped. Every offset derived from it is checked
    // against the real buffer, and the node chain is bounded so a corrupted
    // `next_offset` can neither index out of bounds nor loop forever.
    let file_end = std::cmp::min(interpreted_header.file_size as usize, buf.len());
    let node_offset = interpreted_header.node_offset as usize;
    let num_buckets = interpreted_header
        .node_offset
        .checked_sub(interpreted_header.bucket_offset)
        .map(|bucket_bytes| bucket_bytes / 4)
        .filter(|&num_buckets| num_buckets > 0)
        .ok_or_else(|| {
            AconfigStorageError::BytesParseFail(anyhow!(
                "invalid bucket offset {} / node offset {} in flag table header",
                interpreted_header.bucket_offset,
                interpreted_header.node_offset
            ))
        })?;
    let bucket_index = FlagTableNode::find_bucket_index(package_id, flag, num_buckets);

    // `bucket_index < num_buckets`, so `bucket_offset + 4 * bucket_index < node_offset`.
    let mut pos = (interpreted_header.bucket_offset + 4 * bucket_index) as usize;
    let mut flag_node_offset = read_u32_from_bytes(buf, &mut pos)? as usize;
    if flag_node_offset < node_offset || flag_node_offset >= file_end {
        return Ok(None);
    }

    // A well-formed table has `num_flags` nodes; visiting more means a cycle.
    let mut remaining_nodes = interpreted_header.num_flags;
    loop {
        if remaining_nodes == 0 {
            return Err(AconfigStorageError::BytesParseFail(anyhow!(
                "flag table node chain is longer than the number of flags"
            )));
        }
        remaining_nodes -= 1;
        let interpreted_node = FlagTableNode::from_bytes(&buf[flag_node_offset..])?;
        if interpreted_node.package_id == package_id && interpreted_node.flag_name == flag {
            return Ok(Some(FlagReadContext {
                flag_type: interpreted_node.flag_type,
                flag_index: interpreted_node.flag_index,
            }));
        }
        match interpreted_node.next_offset {
            Some(offset) => {
                let offset = offset as usize;
                if offset < node_offset || offset >= file_end {
                    return Err(AconfigStorageError::InvalidStorageFileOffset(anyhow!(
                        "flag table node offset {} is out of range",
                        offset
                    )));
                }
                flag_node_offset = offset;
            }
            None => return Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aconfig_storage_file::{test_utils::create_test_flag_table, DEFAULT_FILE_VERSION};

    #[test]
    // this test point locks down table query
    fn test_flag_query() {
        let flag_table = create_test_flag_table(DEFAULT_FILE_VERSION).into_bytes();
        let baseline = vec![
            (0, "enabled_ro", StoredFlagType::ReadOnlyBoolean, 1u16),
            (0, "enabled_rw", StoredFlagType::ReadWriteBoolean, 2u16),
            (2, "enabled_rw", StoredFlagType::ReadWriteBoolean, 1u16),
            (1, "disabled_rw", StoredFlagType::ReadWriteBoolean, 0u16),
            (1, "enabled_fixed_ro", StoredFlagType::FixedReadOnlyBoolean, 1u16),
            (1, "enabled_ro", StoredFlagType::ReadOnlyBoolean, 2u16),
            (2, "enabled_fixed_ro", StoredFlagType::FixedReadOnlyBoolean, 0u16),
            (0, "disabled_rw", StoredFlagType::ReadWriteBoolean, 0u16),
        ];
        for (package_id, flag_name, flag_type, flag_index) in baseline.into_iter() {
            let flag_context =
                find_flag_read_context(&flag_table[..], package_id, flag_name).unwrap().unwrap();
            assert_eq!(flag_context.flag_type, flag_type);
            assert_eq!(flag_context.flag_index, flag_index);
        }
    }

    #[test]
    // this test point locks down table query of a non exist flag
    fn test_not_existed_flag_query() {
        let flag_table = create_test_flag_table(DEFAULT_FILE_VERSION).into_bytes();
        let flag_context = find_flag_read_context(&flag_table[..], 1, "disabled_fixed_ro").unwrap();
        assert_eq!(flag_context, None);
        let flag_context = find_flag_read_context(&flag_table[..], 2, "disabled_rw").unwrap();
        assert_eq!(flag_context, None);
    }

    #[test]
    // bucket/node offsets that would underflow or give zero buckets are errors
    fn test_invalid_bucket_offsets_error() {
        for version in 1..=MAX_SUPPORTED_FILE_VERSION {
            let mut table = create_test_flag_table(version);
            table.header.node_offset = table.header.bucket_offset - 1;
            assert!(find_flag_read_context(&table.into_bytes()[..], 0, "enabled_ro").is_err());

            let mut table = create_test_flag_table(version);
            table.header.node_offset = table.header.bucket_offset;
            assert!(find_flag_read_context(&table.into_bytes()[..], 0, "enabled_ro").is_err());
        }
    }

    #[test]
    // a truncated file is an error, not a panic
    fn test_truncated_file_errors() {
        let flag_table = create_test_flag_table(DEFAULT_FILE_VERSION).into_bytes();
        for len in 0..flag_table.len() {
            // Depending on where the cut lands this is Err or Ok(None), never a panic.
            let _ = find_flag_read_context(&flag_table[..len], 0, "enabled_ro");
        }
    }

    #[test]
    // a corrupted next_offset (out of range, or a cycle) is an error, not a
    // panic or an infinite loop
    fn test_corrupted_node_chain_errors() {
        let mut table = create_test_flag_table(DEFAULT_FILE_VERSION);
        let first_node_offset = table.header.node_offset;
        // Every bucket points to the first node, which points to itself.
        for bucket in table.buckets.iter_mut() {
            *bucket = Some(first_node_offset);
        }
        table.nodes[0].next_offset = Some(first_node_offset);
        let bytes = table.into_bytes();
        assert!(find_flag_read_context(&bytes[..], 99, "not_in_table").is_err());

        let mut table = create_test_flag_table(DEFAULT_FILE_VERSION);
        for bucket in table.buckets.iter_mut() {
            *bucket = Some(first_node_offset);
        }
        table.nodes[0].next_offset = Some(0x7fff_fff0);
        let bytes = table.into_bytes();
        assert!(find_flag_read_context(&bytes[..], 99, "not_in_table").is_err());
    }

    #[test]
    // this test point locks down query error when file has a higher version
    fn test_higher_version_storage_file() {
        let mut table = create_test_flag_table(DEFAULT_FILE_VERSION);
        table.header.version = MAX_SUPPORTED_FILE_VERSION + 1;
        let flag_table = table.into_bytes();
        let error = find_flag_read_context(&flag_table[..], 0, "enabled_ro").unwrap_err();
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
