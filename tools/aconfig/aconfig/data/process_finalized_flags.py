#!/usr/bin/env python3
#
# Copyright (C) 2016 The Android Open Source Project
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#      http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.

import sys
import os

from protos import aconfig_internal_pb2

def extract_finalized_flags(flag_file):
  # The same flag may appear many times, but we only want it once.
  finalized_flags_for_sdk = set()

  with open(flag_file, 'r') as f:
    for line in f:
      parts = line.strip().split(' ')
      if len(parts) > 0 and parts[0]:
        finalized_flags_for_sdk.add(parts[0])

  return finalized_flags_for_sdk

def remove_duplicate_flags(all_flags_with_duplicates):
  seen_flags = set()
  result_flags = {}

  for sdk in sorted(all_flags_with_duplicates.keys()):
    flags_for_sdk = set()
    for flag in all_flags_with_duplicates[sdk]:
      if flag not in seen_flags:
        flags_for_sdk.add(flag)
        seen_flags.add(flag)
    result_flags[sdk] = flags_for_sdk

  return result_flags

def build_proto(all_flags):
  finalized_flags = aconfig_internal_pb2.finalized_flags()
  for api_level, qualified_name_list in all_flags.items():
    for qualified_name in qualified_name_list:
      package_name, flag_name = qualified_name.rsplit('.', 1)
      finalized_flag = aconfig_internal_pb2.finalized_flag()
      finalized_flag.name = flag_name
      finalized_flag.package = package_name
      finalized_flag.min_sdk = api_level
      finalized_flags.finalized_flag.append(finalized_flag)
  return finalized_flags

if __name__ == '__main__':
  if len(sys.argv) == 1:
    sys.exit('No finalized flag files provided.')
  all_api_info_dir = sys.argv[1:]

  all_flags_with_duplicates = {}
  for sdk_dir in os.listdir(all_api_info_dir):
    sdk_level = sdk_dir.rsplit('/', 1)
    print('sdk_level:', sdk_level)
    flag_file_path = os.path.join(sdk_dir, 'flags.txt')
    print('flag_file_path:', flag_file_path)
    finalized_flags_for_sdk = extract_finalized_flags(path)
    all_flags_with_duplicates[int(api_level)] = finalized_flags_for_sdk
  all_flags = remove_duplicate_flags(all_flags_with_duplicates)
  finalized_flags = build_proto(all_flags)
  sys.stdout.buffer.write(finalized_flags.SerializeToString())
