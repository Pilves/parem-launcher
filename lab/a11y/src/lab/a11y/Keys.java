package lab.a11y;

import android.inputmethodservice.InputMethodService;
import android.view.View;
import android.view.inputmethod.InputConnection;

/** A keyboard without keys, so typing arrives like from any on-screen keyboard. */
public class Keys extends InputMethodService {
    static volatile Keys self;
    @Override public void onCreate() { super.onCreate(); self = this; }
    @Override public void onDestroy() { self = null; super.onDestroy(); }
    @Override public boolean onEvaluateFullscreenMode() { return false; }
    @Override public View onCreateInputView() {
        // A plain View would fill the screen and hide the app under test.
        return new View(this) { @Override protected void onMeasure(int w, int h) { setMeasuredDimension(MeasureSpec.getSize(w), 2); } };
    }
    static boolean commit(String text) {
        InputConnection in = self == null ? null : self.getCurrentInputConnection();
        if (in == null) return false;
        return text.isEmpty() ? in.deleteSurroundingText(500, 500) : in.commitText(text, 1);
    }
}
