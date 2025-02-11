/*
* Copyright (C) 2023 The Android Open Source Project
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
//! Functions to extract finalized flag information from
//! /prebuilts/sdk/#/finalized-flags.txt.
//! These functions are very specific to that file setup as well as the format
//! of the files (just a list of the fully-qualified flag names).
//! There are also some helper functions for local building using cargo. These
//! functions are only invoked via cargo for quick local testing and will not
//! be used during actual soong building. They are marked as such.
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::{self, BufRead};
use std::num::ParseIntError;
use std::path::PathBuf;

/// Just the fully qualified flag name (package_name.flag_name).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FinalizedFlag {
    /// Name of the flag.
    pub flag_name: String,
    /// Name of the package.
    pub package_name: String,
}

// DO NOT USE outside of cargo, as this fn makes assumptions about the working
// directory which we should not rely on for actual builds. It is reasonable
// to assume that this is being called from the aconfig directory as it is used
// for local development and the cargo workspace for our project is
// build/make/tools/aconfig. This is meant to get the list of finalized flag
// files provided by the filegroup + "locations" in soong.
// Cargo-only usage is asserted via implementation of
// read_files_to_map_using_env, the only public cargo-only fn.
#[allow(dead_code)] // Used in cargo builds.
fn read_files_to_map_using_env_internal() -> Result<HashMap<i32, Vec<FinalizedFlag>>> {
    let mut current_dir = std::env::current_dir()?;

    // Path of aconfig from the top of tree.
    let aconfig_path = PathBuf::from("build/make/tools/aconfig");

    // Path of SDK files from the top of tree.
    let sdk_dir_path = PathBuf::from("prebuilts/sdk");

    // Iterate up the directory structure until we have the base aconfig dir.
    while !current_dir.canonicalize()?.ends_with(&aconfig_path) {
        if let Some(parent) = current_dir.parent() {
            current_dir = parent.to_path_buf();
        } else {
            return Err(anyhow!("Cannot execute outside of aconfig."));
        }
    }

    // Remove the aconfig path, leaving the top of the tree.
    for _ in 0..aconfig_path.components().count() {
        current_dir.pop();
    }

    // Get the absolute path of the sdk files.
    current_dir.push(sdk_dir_path);

    let mut flag_files = Vec::new();

    // Search all sub-dirs in prebuilts/sdk for finalized-flags.txt files.
    // The files are in prebuilts/sdk/<api level>/finalized-flags.txt.
    let api_level_dirs = fs::read_dir(current_dir)?;
    for api_level_dir in api_level_dirs {
        if api_level_dir.is_err() {
            eprintln!("Error opening directory: {}", api_level_dir.err().unwrap());
            continue;
        }

        // Skip non-directories.
        let api_level_dir_path = api_level_dir.unwrap().path();
        if !api_level_dir_path.is_dir() {
            continue;
        }

        // Some directories were created before trunk stable and don't have
        // flags, or aren't api level directories at all.
        let flag_file_path = api_level_dir_path.join("finalized-flags.txt");
        if !flag_file_path.exists() {
            continue;
        }

        if let Some(path) = flag_file_path.to_str() {
            flag_files.push(path.to_string());
        } else {
            eprintln!("Error converting path to string: {:?}", flag_file_path);
        }
    }

    read_files_to_map_using_path(flag_files)
}

/// Wrapper to prevent #read_files_to_map_using_env_internal from being called
/// when not using cargo. Will return Err unless building with cargo!
pub fn read_files_to_map_using_env() -> Result<HashMap<i32, Vec<FinalizedFlag>>> {
    #[cfg(feature = "cargo")]
    {
        read_files_to_map_using_env_internal()
    }

    #[cfg(not(feature = "cargo"))]
    {
        Err(anyhow!("Do not use #read_files_to_map_using_env outside of cargo."))
    }
}

/// For each file, extracts the qualified flag names into a FinalizedFlag, then
/// enters them in a map at the API level corresponding to their directory.
/// Ex: /prebuilts/sdk/35/finalized-flags.txt -> {36, [flag1, flag2]}.
pub fn read_files_to_map_using_path(
    flag_files: Vec<String>,
) -> Result<HashMap<i32, Vec<FinalizedFlag>>> {
    let mut data_map: HashMap<i32, Vec<FinalizedFlag>> = HashMap::new();

    for flag_file in flag_files {
        // Split /path/sdk/<int>/finalized-flags.txt -> ['/path/sdk', 'int', 'finalized-flags.txt'].
        let flag_file_split: Vec<String> =
            flag_file.clone().rsplitn(3, '/').map(|s| s.to_string()).collect();
        let api_level_string = &flag_file_split[1];

        // There are some other directories/files in prebuilts/sdk, skip all
        // that aren't ints.
        let api_level_res: Result<i32, ParseIntError> = api_level_string.parse();
        if api_level_res.is_err() {
            continue;
        }
        let api_level: i32 = api_level_res.unwrap();

        let file = fs::File::open(flag_file)?;
        let reader = io::BufReader::new(file);
        let mut finalized_flags_for_level: Vec<FinalizedFlag> = Vec::new();

        for qualified_flag_name in reader.lines() {
            // Split the qualified flag name into package and flag name:
            // com.my.package.name.my_flag_name -> ['com.my.package.name', 'my_flag_name'].
            let mut flag: Vec<String> =
                qualified_flag_name?.rsplitn(2, '.').map(|s| s.to_string()).collect();

            if flag.len() != 2 {
                continue;
            }
            let package_name = flag.pop().unwrap();
            let flag_name = flag.pop().unwrap();

            finalized_flags_for_level.push(FinalizedFlag { flag_name, package_name });
        }

        data_map.insert(api_level, finalized_flags_for_level);
    }

    Ok(data_map)
}
