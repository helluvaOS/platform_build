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

//! package table query module defines the package table file read from mapped bytes

use crate::AconfigStorageError;
use aconfig_storage_file::{
    package_table::PackageTableHeader, package_table::PackageTableNode, read_u32_from_bytes,
    MAX_SUPPORTED_FILE_VERSION,
};
use anyhow::anyhow;

/// Package table query return
#[derive(PartialEq, Debug)]
pub struct PackageReadContext {
    pub package_id: u32,
    pub boolean_start_index: u32,
    pub fingerprint: u64,
}

/// Smallest possible serialized `PackageTableNode` (version 1): name length
/// (4) + empty name + package_id (4) + boolean_start_index (4) + next_offset (4).
const MIN_NODE_BYTES: usize = 16;

/// Query package read context: package id and start index
pub fn find_package_read_context(
    buf: &[u8],
    package: &str,
) -> Result<Option<PackageReadContext>, AconfigStorageError> {
    let interpreted_header = PackageTableHeader::from_bytes(buf)?;
    if interpreted_header.version > MAX_SUPPORTED_FILE_VERSION {
        return Err(AconfigStorageError::HigherStorageFileVersion(anyhow!(
            "Cannot read storage file with a higher version of {} with lib version {}",
            interpreted_header.version,
            MAX_SUPPORTED_FILE_VERSION
        )));
    }

    // The header is untrusted input: it may be truncated, corrupted, or claim
    // a larger file than was mapped. Every offset derived from it is checked
    // against the real buffer, nothing is read past the end of the file, and
    // the node chain is bounded so a corrupted `next_offset` can neither index
    // out of bounds nor loop forever.
    let file_end = std::cmp::min(interpreted_header.file_size as usize, buf.len());
    let file = &buf[..file_end];
    let node_offset = interpreted_header.node_offset as usize;
    let num_buckets = interpreted_header
        .node_offset
        .checked_sub(interpreted_header.bucket_offset)
        .map(|bucket_bytes| bucket_bytes / 4)
        .filter(|&num_buckets| num_buckets > 0)
        .ok_or_else(|| {
            AconfigStorageError::BytesParseFail(anyhow!(
                "invalid bucket offset {} / node offset {} in package table header",
                interpreted_header.bucket_offset,
                interpreted_header.node_offset
            ))
        })?;
    let bucket_index = PackageTableNode::find_bucket_index(package, num_buckets);

    // `bucket_index < num_buckets`, so `bucket_offset + 4 * bucket_index < node_offset`.
    let mut pos = (interpreted_header.bucket_offset + 4 * bucket_index) as usize;
    let mut package_node_offset = read_u32_from_bytes(file, &mut pos)? as usize;
    // An empty bucket is stored as offset 0; any other offset must point into
    // the node section of the file, otherwise the file is corrupted or
    // truncated and the package's existence cannot be determined.
    if package_node_offset == 0 {
        return Ok(None);
    }
    if package_node_offset < node_offset || package_node_offset >= file_end {
        return Err(AconfigStorageError::InvalidStorageFileOffset(anyhow!(
            "package table bucket offset {} is out of range",
            package_node_offset
        )));
    }

    // A well-formed table has `num_packages` nodes; visiting more means a cycle.
    // `num_packages` comes from the header too, so also bound it by the number
    // of nodes that physically fit in the node section (a node is at least
    // `MIN_NODE_BYTES`), or a corrupted `num_packages` would make the cycle
    // check take billions of iterations.
    let max_nodes = (file_end - node_offset) / MIN_NODE_BYTES;
    let mut remaining_nodes = std::cmp::min(interpreted_header.num_packages as usize, max_nodes);
    loop {
        if remaining_nodes == 0 {
            return Err(AconfigStorageError::BytesParseFail(anyhow!(
                "package table node chain is longer than the number of packages"
            )));
        }
        remaining_nodes -= 1;
        let interpreted_node =
            PackageTableNode::from_bytes(&file[package_node_offset..], interpreted_header.version)?;
        if interpreted_node.package_name == package {
            return Ok(Some(PackageReadContext {
                package_id: interpreted_node.package_id,
                boolean_start_index: interpreted_node.boolean_start_index,
                fingerprint: interpreted_node.fingerprint,
            }));
        }
        match interpreted_node.next_offset {
            Some(offset) => {
                let offset = offset as usize;
                if offset < node_offset || offset >= file_end {
                    return Err(AconfigStorageError::InvalidStorageFileOffset(anyhow!(
                        "package table node offset {} is out of range",
                        offset
                    )));
                }
                package_node_offset = offset;
            }
            None => return Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aconfig_storage_file::{test_utils::create_test_package_table, DEFAULT_FILE_VERSION};

    #[test]
    // this test point locks down table query
    fn test_package_query() {
        let package_table = create_test_package_table(DEFAULT_FILE_VERSION).into_bytes();
        let package_context =
            find_package_read_context(&package_table[..], "com.android.aconfig.storage.test_1")
                .unwrap()
                .unwrap();
        let expected_package_context =
            PackageReadContext { package_id: 0, boolean_start_index: 0, fingerprint: 0 };
        assert_eq!(package_context, expected_package_context);
        let package_context =
            find_package_read_context(&package_table[..], "com.android.aconfig.storage.test_2")
                .unwrap()
                .unwrap();
        let expected_package_context =
            PackageReadContext { package_id: 1, boolean_start_index: 3, fingerprint: 0 };
        assert_eq!(package_context, expected_package_context);
        let package_context =
            find_package_read_context(&package_table[..], "com.android.aconfig.storage.test_4")
                .unwrap()
                .unwrap();
        let expected_package_context =
            PackageReadContext { package_id: 2, boolean_start_index: 6, fingerprint: 0 };
        assert_eq!(package_context, expected_package_context);
    }

    #[test]
    // this test point locks down table query
    fn test_package_query_v2() {
        let package_table = create_test_package_table(2).into_bytes();
        let package_context =
            find_package_read_context(&package_table[..], "com.android.aconfig.storage.test_1")
                .unwrap()
                .unwrap();
        let expected_package_context = PackageReadContext {
            package_id: 0,
            boolean_start_index: 0,
            fingerprint: 15248948510590158086u64,
        };
        assert_eq!(package_context, expected_package_context);
        let package_context =
            find_package_read_context(&package_table[..], "com.android.aconfig.storage.test_2")
                .unwrap()
                .unwrap();
        let expected_package_context = PackageReadContext {
            package_id: 1,
            boolean_start_index: 3,
            fingerprint: 4431940502274857964u64,
        };
        assert_eq!(package_context, expected_package_context);
        let package_context =
            find_package_read_context(&package_table[..], "com.android.aconfig.storage.test_4")
                .unwrap()
                .unwrap();
        let expected_package_context = PackageReadContext {
            package_id: 2,
            boolean_start_index: 6,
            fingerprint: 16233229917711622375u64,
        };
        assert_eq!(package_context, expected_package_context);
    }

    #[test]
    // this test point locks down table query of a non exist package
    fn test_not_existed_package_query() {
        // this will land at an empty bucket
        let package_table = create_test_package_table(DEFAULT_FILE_VERSION).into_bytes();
        let package_context =
            find_package_read_context(&package_table[..], "com.android.aconfig.storage.test_3")
                .unwrap();
        assert_eq!(package_context, None);
        // this will land at the end of a linked list
        let package_context =
            find_package_read_context(&package_table[..], "com.android.aconfig.storage.test_5")
                .unwrap();
        assert_eq!(package_context, None);
    }

    #[test]
    // bucket/node offsets that would underflow or give zero buckets are errors
    fn test_invalid_bucket_offsets_error() {
        let mut table = create_test_package_table(DEFAULT_FILE_VERSION);
        table.header.node_offset = table.header.bucket_offset - 1;
        let bytes = table.into_bytes();
        assert!(
            find_package_read_context(&bytes[..], "com.android.aconfig.storage.test_1").is_err()
        );

        let mut table = create_test_package_table(DEFAULT_FILE_VERSION);
        table.header.node_offset = table.header.bucket_offset;
        let bytes = table.into_bytes();
        assert!(
            find_package_read_context(&bytes[..], "com.android.aconfig.storage.test_1").is_err()
        );
    }

    #[test]
    // a truncated file is an error, not a panic and not "package not found"
    fn test_truncated_file_errors() {
        for version in 1..=MAX_SUPPORTED_FILE_VERSION {
            let package_table = create_test_package_table(version).into_bytes();
            // test_4 is the last node in the file, so no proper prefix of the
            // file can answer the query.
            for len in 0..package_table.len() {
                assert!(
                    find_package_read_context(
                        &package_table[..len],
                        "com.android.aconfig.storage.test_4"
                    )
                    .is_err(),
                    "version {} truncated to {} bytes",
                    version,
                    len
                );
            }
        }
    }

    #[test]
    // the header's file_size is not trusted over the real buffer length: a
    // bucket pointing past the real end of the buffer is an error
    fn test_file_size_larger_than_buffer_errors() {
        let mut table = create_test_package_table(DEFAULT_FILE_VERSION);
        table.header.file_size = u32::MAX;
        for bucket in table.buckets.iter_mut() {
            *bucket = Some(0x7fff_fff0);
        }
        let bytes = table.into_bytes();
        assert!(
            find_package_read_context(&bytes[..], "com.android.aconfig.storage.test_1").is_err()
        );
    }

    #[test]
    // a cyclic node chain is an error, not an infinite loop, whatever the
    // header claims as num_packages
    fn test_cyclic_node_chain_errors() {
        for num_packages in [3, u32::MAX] {
            let mut table = create_test_package_table(DEFAULT_FILE_VERSION);
            let first_node_offset = table.header.node_offset;
            for bucket in table.buckets.iter_mut() {
                *bucket = Some(first_node_offset);
            }
            table.nodes[0].next_offset = Some(first_node_offset);
            table.header.num_packages = num_packages;
            let bytes = table.into_bytes();
            let start = std::time::Instant::now();
            assert!(find_package_read_context(&bytes[..], "not_in_table").is_err());
            assert!(start.elapsed() < std::time::Duration::from_secs(1));
        }
    }

    #[test]
    // this test point locks down query error when file has a higher version
    fn test_higher_version_storage_file() {
        let mut table = create_test_package_table(DEFAULT_FILE_VERSION);
        table.header.version = MAX_SUPPORTED_FILE_VERSION + 1;
        let package_table = table.into_bytes();
        let error =
            find_package_read_context(&package_table[..], "com.android.aconfig.storage.test_1")
                .unwrap_err();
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
