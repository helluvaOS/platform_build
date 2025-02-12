package res.testdata.annotation;

@res.testdata.annotation.RuntimeAnnotation
public class AnnotationUsage {

    private final int mSourceAnnField;

    public AnnotationUsage(@res.testdata.annotation.SourceAnnotation int sourceAnnField) {
        mSourceAnnField = sourceAnnField;
    }

    public @res.testdata.annotation.SourceAnnotation int getSourceAnnField() {
        return mSourceAnnField;
    }
}
