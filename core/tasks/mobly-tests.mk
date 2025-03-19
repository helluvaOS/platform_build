# Copyright (C) 2025 The Android Open Source Project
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

# General test suite for Mobly host-based tests (non-compatibility). It replaces
# the usage of the deprecated `general-tests` suite for Mobly.
.PHONY: mobly-tests
mobly_tests_zip := $(PRODUCT_OUT)/mobly-tests.zip

$(mobly_tests_zip) : $(COMPATIBILITY.mobly-tests.FILES) $(SOONG_ZIP)
	echo $(sort $(COMPATIBILITY.mobly-tests.FILES)) | tr " " "\n" > $@.list
	grep $(HOST_OUT_TESTCASES) $@.list > $@-host.list || true
	$(hide) $(SOONG_ZIP) -d -o $@ -C $(HOST_OUT) -l $@-host.list -sha256
	rm -f $@.list $@-host.list

mobly-tests: $(mobly_tests_zip)
$(call dist-for-goals, mobly-tests, $(mobly_tests_zip))

$(call declare-1p-container,$(mobly_tests_zip),)
$(call declare-container-license-deps,$(mobly_tests_zip),$(COMPATIBILITY.mobly-tests.FILES),$(PRODUCT_OUT)/:/)

mobly_tests_zip :=
