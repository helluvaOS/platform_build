package com.android.dependencymapper;

import org.junit.Test;

import static org.junit.Assert.assertEquals;

import com.android.dependencymapper.Utils;

public class UtilsTest {

    @Test
    public void testTrimAndConvertToPackageBasedPath() {
        String testPath1 = "com/android/storage/StorageManager.class";
        String testPath2 = "com/android/package/PackageManager$Package.class";

        String expectedPackageBasedPath1 = "com.android.storage.StorageManager";
        String expectedPackageBasedPath2 = "com.android.package.PackageManager$Package";

        assertEquals("Package Based Path not constructed correctly",
                expectedPackageBasedPath1, Utils.trimAndConvertToPackageBasedPath(testPath1));
        assertEquals("Package Based Path not constructed correctly",
                expectedPackageBasedPath2, Utils.trimAndConvertToPackageBasedPath(testPath2));
    }

    @Test
    public void testBuildPackagePrependedClassSource() {
        String qualifiedClassPath1 = "com.android.storage.StorageManager";
        String sourcePath1 = "StorageManager.java";
        String qualifiedClassPath2 = "com.android.package.PackageManager$Package";
        String sourcePath2 = "PackageManager.java";
        String qualifiedClassPath3 = "com.android.storage.StorageManager$Storage";
        String sourcePath3 = "StorageManager$Storage.java";


        String expectedPackagePrependedPath1 = "com.android.storage.StorageManager.java";
        String expectedPackagePrependedPath2 = "com.android.package.PackageManager.java";
        String expectedPackagePrependedPath3 = "com.android.storage.StorageManager$Storage.java";

        assertEquals("Package Prepended Class Source not constructed correctly",
                expectedPackagePrependedPath1,
                Utils.buildPackagePrependedClassSource(qualifiedClassPath1, sourcePath1));
        assertEquals("Package Prepended Class Source not constructed correctly",
                expectedPackagePrependedPath2,
                Utils.buildPackagePrependedClassSource(qualifiedClassPath2, sourcePath2));
        assertEquals("Package Prepended Class Source not constructed correctly",
                expectedPackagePrependedPath3,
                Utils.buildPackagePrependedClassSource(qualifiedClassPath3, sourcePath3));
    }
}
