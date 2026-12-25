package lab.home;
import android.app.Activity;
import android.content.Intent;
import android.os.*;
import android.util.Log;
import android.view.*;

/** The smallest possible home screen. It only logs when touches arrive. */
public class Home extends Activity {
    static void log(String s) { Log.i("LABHOME", s + " at " + SystemClock.uptimeMillis()); }
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_SHOW_WALLPAPER);
        getWindow().setBackgroundDrawable(new android.graphics.drawable.ColorDrawable(0));
        setContentView(new View(this));
    }
    @Override protected void onNewIntent(Intent i) { super.onNewIntent(i); log("intent"); }
    @Override protected void onResume() { super.onResume(); log("resume"); }
    @Override public void onWindowFocusChanged(boolean f) { log("focus " + f); }
    @Override public boolean dispatchTouchEvent(MotionEvent e) {
        if (e.getActionMasked() != MotionEvent.ACTION_MOVE) log("touch " + e.getActionMasked() + " y=" + (int) e.getRawY());
        return true;
    }
}
