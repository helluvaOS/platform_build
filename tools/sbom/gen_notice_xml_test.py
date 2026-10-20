#!/usr/bin/env python3
#
# Copyright (C) 2026 The Android Open Source Project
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

import gzip
from pathlib import Path
import sqlite3
import tempfile
import unittest
from unittest import mock
import xml.etree.ElementTree as ElementTree

import gen_notice_xml


class GenNoticeXmlTest(unittest.TestCase):
  """Exercise NOTICE generation with an isolated compliance metadata DB."""

  def setUp(self):
    tmp = tempfile.TemporaryDirectory()
    self.addCleanup(tmp.cleanup)
    self.root = Path(tmp.name)
    self.product_out = self.root / 'out' / 'target' / 'product' / 'device'
    self.soong_out = self.root / 'out' / 'soong'
    self.db_path = self.root / 'compliance-metadata.db'
    self.conn = sqlite3.connect(self.db_path)
    self.addCleanup(self.conn.close)
    # Only the columns consumed by the NOTICE metadata reader are needed.
    self.conn.executescript("""
        CREATE TABLE modules (
          id INTEGER PRIMARY KEY,
          name TEXT DEFAULT '',
          package TEXT DEFAULT '',
          module_type TEXT DEFAULT '',
          base_module_type TEXT DEFAULT '',
          pkg_default_applicable_licenses TEXT DEFAULT '',
          licenses TEXT DEFAULT '',
          lic_license_text TEXT DEFAULT '',
          built_files TEXT DEFAULT '',
          installed_files TEXT DEFAULT '',
          static_dep_files TEXT DEFAULT '',
          whole_static_dep_files TEXT DEFAULT '',
          cipd_src TEXT DEFAULT '',
          prebuilt_src_file TEXT DEFAULT ''
        );
        CREATE TABLE make_metadata (
          installed_file TEXT,
          module_path TEXT DEFAULT '',
          is_soong_module TEXT DEFAULT '',
          is_prebuilt_make_module TEXT DEFAULT '',
          product_copy_files TEXT DEFAULT '',
          kernel_module_copy_files TEXT DEFAULT '',
          is_platform_generated TEXT DEFAULT '',
          license_text TEXT DEFAULT ''
        );
        """)

  def _add_module(self, name, license_text, installed_file='',
                  static_deps=(), whole_static_deps=(), package_default=False):
    package = self.root / 'packages' / name
    package.mkdir(parents=True)
    (package / 'METADATA').write_text(f'name: "{name}"', encoding='utf-8')
    license_path = ''
    if license_text is not None:
      license_path = str(package / 'LICENSE')
      Path(license_path).write_text(license_text, encoding='utf-8')
    license_name = name + '_license'
    self.conn.execute(
        'INSERT INTO modules (name, package, module_type, lic_license_text) '
        'VALUES (?, ?, ?, ?)',
        (license_name, str(package), 'license', license_path))
    if package_default:
      self.conn.execute(
          'INSERT INTO modules '
          '(name, module_type, pkg_default_applicable_licenses) '
          'VALUES (?, ?, ?)',
          ('//' + str(package), 'package', license_name))
    built_file = str(self.soong_out / name / (name if installed_file else name + '.a'))
    self.conn.execute(
        'INSERT INTO modules '
        '(name, package, module_type, licenses, built_files, installed_files, '
        'static_dep_files, whole_static_dep_files) '
        'VALUES (?, ?, ?, ?, ?, ?, ?, ?)',
        (name, str(package), 'cc_binary' if installed_file else 'cc_library_static',
         '' if package_default else license_name, built_file, installed_file,
         ' '.join(static_deps), ' '.join(whole_static_deps)))
    if installed_file:
      self.conn.execute(
          'INSERT INTO make_metadata '
          '(installed_file, module_path, is_soong_module) VALUES (?, ?, ?)',
          (installed_file, str(package), 'true'))
    return built_file

  def _installed_path(self, partition, name='example'):
    return str(self.product_out / partition / 'bin' / name)

  def _generate(self, partition):
    self.conn.commit()
    output_dir = self.root / 'notices' / partition
    output_dir.mkdir(parents=True, exist_ok=True)
    output_file = output_dir / 'NOTICE.xml.gz'
    argv = [
        'gen_notice_xml',
        '--metadata', str(self.db_path),
        '--product_out', str(self.product_out),
        '--soong_out', str(self.soong_out),
        '--partition', partition,
        '--output_file', str(output_file),
    ]
    with mock.patch('sys.argv', argv):
      try:
        gen_notice_xml.main()
      finally:
        # main() owns an in-memory copy of the DB.
        if getattr(gen_notice_xml, 'db', None) is not None:
          gen_notice_xml.db.conn.close()
    with gzip.open(output_file, 'rb') as notice:
      return ElementTree.parse(notice).getroot()

  def _assert_licenses(self, notice, expected):
    contents = notice.findall('file-content')
    by_id = {item.attrib['contentId']: item.text for item in contents}
    self.assertEqual(len(contents), len(by_id), 'Duplicate license text blocks')
    actual = set()
    for item in notice.findall('file-name'):
      content_id = item.attrib['contentId']
      self.assertIn(content_id, by_id)
      actual.add((item.text, by_id[content_id]))
    self.assertEqual(expected, actual)
    self.assertEqual({text for _, text in expected}, set(by_id.values()))

  def test_transitive_static_licenses_in_every_partition(self):
    leaf = self._add_module('leaf', 'Leaf license')
    middle = self._add_module('middle', 'Middle license', static_deps=[leaf])
    partitions = (
        'system', 'vendor', 'product', 'system_ext', 'odm', 'system_dlkm',
        'vendor_dlkm', 'odm_dlkm', 'root', 'ramdisk', 'vendor_ramdisk',
    )
    for partition in partitions:
      self._add_module(
          'parent_' + partition, 'Parent license',
          installed_file=self._installed_path(partition), static_deps=[middle])
    for partition in partitions:
      with self.subTest(partition=partition):
        notice = self._generate(partition)
        self._assert_licenses(notice, {
            (f'/{partition}/bin/example', text)
            for text in ('Parent license', 'Middle license', 'Leaf license')
        })

  def test_system_notice_includes_system_other_static_licenses(self):
    library = self._add_module('library', 'Library license')
    for partition in ('system', 'system_other'):
      self._add_module(
          'parent_' + partition, 'Parent license',
          installed_file=self._installed_path(partition), static_deps=[library])
    self._assert_licenses(self._generate('system'), {
        (f'/{partition}/bin/example', text)
        for partition in ('system', 'system_other')
        for text in ('Parent license', 'Library license')
    })

  def test_whole_static_dependencies_are_transitive(self):
    leaf = self._add_module('leaf', 'Leaf license')
    middle = self._add_module(
        'middle', 'Middle license', whole_static_deps=[leaf])
    self._add_module(
        'parent', 'Parent license', installed_file=self._installed_path('system'),
        whole_static_deps=[middle])
    self._assert_licenses(self._generate('system'), {
        ('/system/bin/example', text)
        for text in ('Parent license', 'Middle license', 'Leaf license')
    })

  def test_mixed_diamond_dependencies_share_one_text_block(self):
    leaf = self._add_module('leaf', 'Shared license')
    left = self._add_module('left', 'Shared license', static_deps=[leaf])
    right = self._add_module('right', 'Right license', whole_static_deps=[leaf])
    self._add_module(
        'parent', 'Parent license', installed_file=self._installed_path('system'),
        static_deps=[left], whole_static_deps=[right])
    notice = self._generate('system')
    self._assert_licenses(notice, {
        ('/system/bin/example', text)
        for text in ('Parent license', 'Shared license', 'Right license')
    })
    # left and leaf have distinct files with identical license contents.
    self.assertEqual(3, len(notice.findall('file-content')))

  def test_common_static_dependency_maps_to_each_installed_parent(self):
    library = self._add_module('library', 'Library license')
    for name in ('first', 'second'):
      self._add_module(
          name, 'Parent license', installed_file=self._installed_path('system', name),
          static_deps=[library])
    self._assert_licenses(self._generate('system'), {
        (f'/system/bin/{name}', text)
        for name in ('first', 'second')
        for text in ('Parent license', 'Library license')
    })

  def test_no_static_dependencies_excludes_unreferenced_modules(self):
    self._add_module('unreferenced', 'Unreferenced license')
    self._add_module(
        'parent', 'Parent license', installed_file=self._installed_path('system'))
    self._assert_licenses(
        self._generate('system'), {('/system/bin/example', 'Parent license')})

  def test_unmapped_static_dependency_is_skipped(self):
    self._add_module(
        'parent', 'Parent license', installed_file=self._installed_path('system'),
        static_deps=[str(self.soong_out / 'unmapped.a')])
    self._assert_licenses(
        self._generate('system'), {('/system/bin/example', 'Parent license')})

  def test_cyclic_static_metadata_visits_each_library_once(self):
    left = self._add_module('left', 'Left license')
    right = self._add_module('right', 'Right license', static_deps=[left])
    self.conn.execute(
        'UPDATE modules SET static_dep_files = ? WHERE name = ?', (right, 'left'))
    self._add_module(
        'parent', 'Parent license', installed_file=self._installed_path('system'),
        static_deps=[left])
    notice = self._generate('system')
    self._assert_licenses(notice, {
        ('/system/bin/example', text)
        for text in ('Parent license', 'Left license', 'Right license')
    })
    self.assertEqual(3, len(notice.findall('file-name')))

  def test_missing_license_text_does_not_hide_transitive_license(self):
    leaf = self._add_module('leaf', 'Leaf license')
    middle = self._add_module('middle', None, static_deps=[leaf])
    self._add_module(
        'parent', 'Parent license', installed_file=self._installed_path('system'),
        static_deps=[middle])
    self._assert_licenses(self._generate('system'), {
        ('/system/bin/example', 'Parent license'),
        ('/system/bin/example', 'Leaf license'),
    })

  def test_parent_without_license_text_includes_static_license(self):
    library = self._add_module('library', 'Library license')
    self._add_module(
        'parent', None, installed_file=self._installed_path('system'),
        static_deps=[library])
    self._assert_licenses(
        self._generate('system'), {('/system/bin/example', 'Library license')})

  def test_static_dependency_uses_package_default_license(self):
    library = self._add_module('library', 'Default license', package_default=True)
    self._add_module(
        'parent', 'Parent license', installed_file=self._installed_path('system'),
        static_deps=[library])
    self._assert_licenses(self._generate('system'), {
        ('/system/bin/example', 'Parent license'),
        ('/system/bin/example', 'Default license'),
    })

  def test_copy_file_without_soong_module_keeps_own_license(self):
    license_file = self.root / 'COPY_LICENSE'
    license_file.write_text('Copy license', encoding='utf-8')
    self.conn.execute(
        'INSERT INTO make_metadata '
        '(installed_file, product_copy_files, license_text) VALUES (?, ?, ?)',
        (self._installed_path('system'), 'source:destination', str(license_file)))
    self._assert_licenses(
        self._generate('system'), {('/system/bin/example', 'Copy license')})

  def test_empty_partition_has_no_licenses(self):
    self._assert_licenses(self._generate('system'), set())


if __name__ == '__main__':
  unittest.main()
