package com.lab.helper;

import android.inputmethodservice.InputMethodService;
import android.os.Handler;
import android.os.Looper;
import android.view.View;
import android.view.inputmethod.InputConnection;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/** A keyboard without keys. The reader types through it, one character at a time. */
public class Keys extends InputMethodService {
    static volatile Keys self;

    @Override public void onCreate() { super.onCreate(); self = this; }
    @Override public void onDestroy() { self = null; super.onDestroy(); }
    @Override public boolean onEvaluateFullscreenMode() { return false; }
    @Override public View onCreateInputView() {
        // A plain View would fill the screen and hide the app under test.
        return new View(this) { @Override protected void onMeasure(int w, int h) { setMeasuredDimension(MeasureSpec.getSize(w), 2); } };
    }

    interface Job { boolean run(InputConnection in); }

    static boolean on(Job job) {
        CountDownLatch done = new CountDownLatch(1);
        boolean[] ok = {false};
        new Handler(Looper.getMainLooper()).post(() -> {
            Keys keys = self;
            InputConnection in = keys == null ? null : keys.getCurrentInputConnection();
            if (in != null) ok[0] = job.run(in);
            done.countDown();
        });
        try { done.await(4, TimeUnit.SECONDS); } catch (InterruptedException ignored) { }
        return ok[0];
    }

    /** The app whose field has the connection. */
    static String client() {
        Keys keys = self;
        return keys == null || keys.getCurrentInputEditorInfo() == null ? "" : String.valueOf(keys.getCurrentInputEditorInfo().packageName);
    }
}
