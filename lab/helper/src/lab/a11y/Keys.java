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
    @Override public View onCreateInputView() { View v = new View(this); v.setMinimumHeight(2); return v; }
    static boolean commit(String text) {
        InputConnection in = self == null ? null : self.getCurrentInputConnection();
        if (in == null) return false;
        return text.isEmpty() ? in.deleteSurroundingText(500, 500) : in.commitText(text, 1);
    }
}
