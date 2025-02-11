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
//! convert_finalized_flags is a build time tool used to convert the finalized
//! flags text files under prebuilts/sdk into structured data (FinalizedFlag
//! struct).
//! This binary is intended to run as part of a genrule to create a json file
//! which is provided to the aconfig binary that creates the codegen.
//! Usage:
//! cargo run -- --flag-files-dir path/to/prebuilts/sdk/finalized-flags.txt file2.txt etc
use anyhow::{anyhow, Result};
use clap::Arg;
use clap::Command;

use convert_finalized_flags::read_files_to_map_using_path;

const FLAGS_DIR_ARG_NAME: &str = "flag-files-dir";

fn cli() -> Command {
    Command::new("convert-finalized-flags")
        .arg(Arg::new(FLAGS_DIR_ARG_NAME).long(FLAGS_DIR_ARG_NAME).required(true).num_args(0..))
}

fn main() -> Result<()> {
    let matches = cli().get_matches();

    // Convert from clap arg format into a vector of all the flag file paths.
    let flag_files: Vec<String> = matches
        .get_many::<String>(FLAGS_DIR_ARG_NAME)
        .ok_or_else(|| anyhow!("Unable to read arg flag files."))?
        .map(|s| s.to_string())
        .collect();

    let finalized_flags_map = read_files_to_map_using_path(flag_files)?;

    // Print the json, don't write directly to the file (the genrule will do this).
    let json_str = serde_json::to_string(&finalized_flags_map).unwrap();
    println!("{}", json_str);

    Ok(())
}
