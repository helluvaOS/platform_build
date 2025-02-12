package com.android.dependencymapper;

import static com.android.dependencymapper.Utils.listClassesInJar;

import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotEquals;

import com.android.dependencymapper.ClassDependencyAnalyzer;
import com.android.dependencymapper.ClassDependencyData;
import com.android.dependencymapper.ClassRelevancyFilter;

import org.junit.Test;

import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.List;
import java.util.Set;

public class ClassRelevancyFilterTest {

    private static final String CLASSES_JAR_PATH =
            "tests/res/testfiles/dependency-mapper-test-data.jar";

    @Test
    public void testClassRelevancyFilter() {
        Path path = Paths.get(CLASSES_JAR_PATH);
        Set<String> classesInJar = listClassesInJar(path);

        // Add a relevancy filter that skips a class.
        String skippedClass = "res.testdata.BaseClass";
        classesInJar.remove(skippedClass);

        // Perform dependency analysis.
        List<ClassDependencyData> classDependencyDataList =
                ClassDependencyAnalyzer.analyze(path, new ClassRelevancyFilter(classesInJar));

        // check that the skipped class is not present in classDepsList
        for (ClassDependencyData dep : classDependencyDataList) {
            assertNotEquals("SkippedClass " + skippedClass + " is present",
                    skippedClass, dep.getQualifiedName());
            assertFalse("SkippedClass " + skippedClass + " is present as dependency of " + dep,
                    dep.getClassDependencies().contains(skippedClass));
        }
    }
}
