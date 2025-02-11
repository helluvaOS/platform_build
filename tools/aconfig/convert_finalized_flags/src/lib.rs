/*
* Copyright (C) 2025 The Android Open Source Project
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
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, BufRead};

/// Just the fully qualified flag name (package_name.flag_name).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct FinalizedFlag {
    /// Name of the flag.
    pub flag_name: String,
    /// Name of the package.
    pub package_name: String,
}

/// Converts a string to an int. Will parse to int even if the string is "X.0".
/// Returns error for "X.1".
fn sdk_version_to_int(numeric_string: &str) -> Result<i32> {
    let float_value = numeric_string.parse::<f64>()?;

    if float_value.fract() == 0.0 {
        Ok(float_value as i32)
    } else {
        Err(anyhow!("Numeric string is float, can't parse to int."))
    }
}

/// For each file, extracts the qualified flag names into a FinalizedFlag, then
/// enters them in a map at the API level corresponding to their directory.
/// Ex: /prebuilts/sdk/35/finalized-flags.txt -> {36, [flag1, flag2]}.
pub fn read_files_to_map_using_path(
    flag_files: Vec<String>,
) -> Result<HashMap<i32, HashSet<FinalizedFlag>>> {
    let mut data_map: HashMap<i32, HashSet<FinalizedFlag>> = HashMap::new();

    for flag_file in flag_files {
        // Split /path/sdk/<int.int>/finalized-flags.txt -> ['/path/sdk', 'int', 'finalized-flags.txt'].
        let flag_file_split: Vec<String> =
            flag_file.clone().rsplitn(3, '/').map(|s| s.to_string()).collect();

        if &flag_file_split[0] != "finalized-flags.txt" {
            return Err(anyhow!("Provided incorrect file, must be finalized-flags.txt"));
        }

        let api_level_string = &flag_file_split[1];

        // For now, skip any directory with full API level, e.g. "36.1". The
        // finalized flag files each contain all flags finalized *up to* that
        // level (including prior levels), so skipping intermediate levels means
        // the flags will be included at the next full number.
        // TODO: b/378936061 - Support full SDK version.
        // In the future, we should error if provided a non-numeric directory.
        let api_level_res: Result<i32> = sdk_version_to_int(api_level_string);
        if api_level_res.is_err() {
            continue;
        }
        let api_level: i32 = api_level_res?;

        let file = fs::File::open(flag_file)?;
        let reader = io::BufReader::new(file);
        let mut finalized_flags_for_level: HashSet<FinalizedFlag> = HashSet::new();

        for qualified_flag_name in reader.lines() {
            // Split the qualified flag name into package and flag name:
            // com.my.package.name.my_flag_name -> ['com.my.package.name', 'my_flag_name'].
            let mut flag: Vec<String> =
                qualified_flag_name?.rsplitn(2, '.').map(|s| s.to_string()).collect();

            if flag.len() != 2 {
                continue;
            }

            let package_name = flag.pop().ok_or(anyhow!("Unexpected missing flag package."))?;
            let flag_name = flag.pop().ok_or(anyhow!("Unexpected missing flag name."))?;
            let finalized_flag = FinalizedFlag { flag_name, package_name };

            // Only add the flag if it wasn't added in a prior file.
            if !data_map.values().any(|flags_set| flags_set.contains(&finalized_flag)) {
                finalized_flags_for_level.insert(finalized_flag);
            }
        }

        if !finalized_flags_for_level.is_empty() {
            data_map.insert(api_level, finalized_flags_for_level);
        }
    }

    Ok(data_map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;
    use tempfile::tempdir;

    const FLAG_FILE_NAME: &str = "finalized-flags.txt";

    // Creates some flags for testing.
    fn create_test_flags() -> Vec<FinalizedFlag> {
        vec![
            FinalizedFlag { flag_name: "name1".to_string(), package_name: "package1".to_string() },
            FinalizedFlag { flag_name: "name2".to_string(), package_name: "package2".to_string() },
            FinalizedFlag { flag_name: "name3".to_string(), package_name: "package3".to_string() },
        ]
    }

    // Writes the fully qualified flag names in the given file.
    fn add_flags_to_file(flag_file: &mut File, flags: &[FinalizedFlag]) {
        for flag in flags {
            let _unused = writeln!(flag_file, "{}.{}", flag.package_name, flag.flag_name);
        }
    }

    #[test]
    fn test_read_flags_one_file() -> io::Result<()> {
        let flags = create_test_flags();

        // Create the file <temp_dir>/35/finalized-flags.txt.
        let temp_dir = tempdir()?;
        let mut file_path = temp_dir.path().to_path_buf();
        file_path.push("35");
        fs::create_dir_all(&file_path)?;
        file_path.push(FLAG_FILE_NAME);
        let mut file = File::create(&file_path)?;

        // Write all flags to the file.
        add_flags_to_file(&mut file, &[flags[0].clone(), flags[1].clone()]);
        let flag_file_path = file_path.to_string_lossy().to_string();

        // Convert to map.
        let map = read_files_to_map_using_path(vec![flag_file_path]).unwrap();

        assert_eq!(map.len(), 1);
        assert!(map.get(&35).unwrap().contains(&flags[0]));
        assert!(map.get(&35).unwrap().contains(&flags[1]));

        Ok(())
    }

    #[test]
    fn test_read_flags_two_files() -> io::Result<()> {
        let flags = create_test_flags();

        // Create the file <temp_dir>/35/finalized-flags.txt and for 36.
        let temp_dir = tempdir()?;
        let mut file_path1 = temp_dir.path().to_path_buf();
        file_path1.push("35");
        fs::create_dir_all(&file_path1)?;
        file_path1.push(FLAG_FILE_NAME);
        let mut file1 = File::create(&file_path1)?;

        let mut file_path2 = temp_dir.path().to_path_buf();
        file_path2.push("36");
        fs::create_dir_all(&file_path2)?;
        file_path2.push(FLAG_FILE_NAME);
        let mut file2 = File::create(&file_path2)?;

        // Write all flags to the files.
        add_flags_to_file(&mut file1, &[flags[0].clone()]);
        add_flags_to_file(&mut file2, &[flags[0].clone(), flags[1].clone(), flags[2].clone()]);
        let flag_file_path1 = file_path1.to_string_lossy().to_string();
        let flag_file_path2 = file_path2.to_string_lossy().to_string();

        // Convert to map.
        let map = read_files_to_map_using_path(vec![flag_file_path1, flag_file_path2]).unwrap();

        // Assert there are two API levels, 35 and 36.
        assert_eq!(map.len(), 2);
        assert!(map.get(&35).unwrap().contains(&flags[0]));

        // 36 should not have the first flag in the set, as it was finalized in
        // an earlier API level.
        assert!(map.get(&36).unwrap().contains(&flags[1]));
        assert!(map.get(&36).unwrap().contains(&flags[2]));

        Ok(())
    }

    #[test]
    fn test_read_flags_full_numbers() -> io::Result<()> {
        let flags = create_test_flags();

        // Create the file <temp_dir>/35/finalized-flags.txt and for 36.
        let temp_dir = tempdir()?;
        let mut file_path1 = temp_dir.path().to_path_buf();
        file_path1.push("35.0");
        fs::create_dir_all(&file_path1)?;
        file_path1.push(FLAG_FILE_NAME);
        let mut file1 = File::create(&file_path1)?;

        let mut file_path2 = temp_dir.path().to_path_buf();
        file_path2.push("36.0");
        fs::create_dir_all(&file_path2)?;
        file_path2.push(FLAG_FILE_NAME);
        let mut file2 = File::create(&file_path2)?;

        // Write all flags to the files.
        add_flags_to_file(&mut file1, &[flags[0].clone()]);
        add_flags_to_file(&mut file2, &[flags[0].clone(), flags[1].clone(), flags[2].clone()]);
        let flag_file_path1 = file_path1.to_string_lossy().to_string();
        let flag_file_path2 = file_path2.to_string_lossy().to_string();

        // Convert to map.
        let map = read_files_to_map_using_path(vec![flag_file_path1, flag_file_path2]).unwrap();

        assert_eq!(map.len(), 2);
        assert!(map.get(&35).unwrap().contains(&flags[0]));
        assert!(map.get(&36).unwrap().contains(&flags[1]));
        assert!(map.get(&36).unwrap().contains(&flags[2]));

        Ok(())
    }

    #[test]
    fn test_read_flags_fractions_round_up() -> io::Result<()> {
        let flags = create_test_flags();

        // Create the file <temp_dir>/35/finalized-flags.txt and for 36.
        let temp_dir = tempdir()?;
        let mut file_path1 = temp_dir.path().to_path_buf();
        file_path1.push("35.1");
        fs::create_dir_all(&file_path1)?;
        file_path1.push(FLAG_FILE_NAME);
        let mut file1 = File::create(&file_path1)?;

        let mut file_path2 = temp_dir.path().to_path_buf();
        file_path2.push("36.0");
        fs::create_dir_all(&file_path2)?;
        file_path2.push(FLAG_FILE_NAME);
        let mut file2 = File::create(&file_path2)?;

        // Write all flags to the files.
        add_flags_to_file(&mut file1, &[flags[0].clone()]);
        add_flags_to_file(&mut file2, &[flags[0].clone(), flags[1].clone(), flags[2].clone()]);
        let flag_file_path1 = file_path1.to_string_lossy().to_string();
        let flag_file_path2 = file_path2.to_string_lossy().to_string();

        // Convert to map.
        let map = read_files_to_map_using_path(vec![flag_file_path1, flag_file_path2]).unwrap();

        // No flags were added in 35. All 35.1 flags were rolled up to 36.
        assert_eq!(map.len(), 1);
        assert!(!map.contains_key(&35));
        assert!(map.get(&36).unwrap().contains(&flags[0]));
        assert!(map.get(&36).unwrap().contains(&flags[1]));
        assert!(map.get(&36).unwrap().contains(&flags[2]));

        Ok(())
    }

    #[test]
    fn test_read_flags_non_numeric() -> io::Result<()> {
        let flags = create_test_flags();

        // Create the file <temp_dir>/35/finalized-flags.txt.
        let temp_dir = tempdir()?;
        let mut file_path = temp_dir.path().to_path_buf();
        file_path.push("35");
        fs::create_dir_all(&file_path)?;
        file_path.push(FLAG_FILE_NAME);
        let mut flag_file = File::create(&file_path)?;

        let mut invalid_path = temp_dir.path().to_path_buf();
        invalid_path.push("sdk-annotations");
        fs::create_dir_all(&invalid_path)?;
        invalid_path.push(FLAG_FILE_NAME);
        File::create(&invalid_path)?;

        // Write all flags to the file.
        add_flags_to_file(&mut flag_file, &[flags[0].clone(), flags[1].clone()]);
        let flag_file_path = file_path.to_string_lossy().to_string();

        // Convert to map.
        let map = read_files_to_map_using_path(vec![
            flag_file_path,
            invalid_path.to_string_lossy().to_string(),
        ])
        .unwrap();

        // No set should be created for sdk-annotations.
        assert_eq!(map.len(), 1);
        assert!(map.get(&35).unwrap().contains(&flags[0]));
        assert!(map.get(&35).unwrap().contains(&flags[1]));

        Ok(())
    }

    #[test]
    fn test_read_flags_wrong_file_err() -> io::Result<()> {
        let flags = create_test_flags();

        // Create the file <temp_dir>/35/finalized-flags.txt.
        let temp_dir = tempdir()?;
        let mut file_path = temp_dir.path().to_path_buf();
        file_path.push("35");
        fs::create_dir_all(&file_path)?;
        file_path.push(FLAG_FILE_NAME);
        let mut flag_file = File::create(&file_path)?;

        let mut pre_flag_path = temp_dir.path().to_path_buf();
        pre_flag_path.push("18");
        fs::create_dir_all(&pre_flag_path)?;
        pre_flag_path.push("some_random_file.txt");
        File::create(&pre_flag_path)?;

        // Write all flags to the file.
        add_flags_to_file(&mut flag_file, &[flags[0].clone(), flags[1].clone()]);
        let flag_file_path = file_path.to_string_lossy().to_string();

        // Convert to map.
        let map = read_files_to_map_using_path(vec![
            flag_file_path,
            pre_flag_path.to_string_lossy().to_string(),
        ]);

        assert!(map.is_err());

        Ok(())
    }
}
