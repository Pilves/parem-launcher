package lab.video;

import android.app.Activity;
import android.media.MediaPlayer;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.util.Log;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.widget.FrameLayout;
import android.widget.TextView;

/** Plays a film from the phone and pauses it when the user leaves. */
public class Plain extends Activity implements SurfaceHolder.Callback {
    private final Handler clock = new Handler(Looper.getMainLooper());
    private MediaPlayer player;
    private TextView count;
    private int ticks;
    private boolean wanted;

    private final Runnable tick = new Runnable() {
        @Override public void run() {
            count.setText(Plain.this.getClass().getSimpleName() + " " + place() / 100);
            if (++ticks % 5 == 0) say("tick");
            clock.postDelayed(this, 200);
        }
    };

    int place() { try { return player == null ? -1 : player.getCurrentPosition(); } catch (IllegalStateException e) { return -2; } }
    void say(String what) { Log.i("LABVID", getClass().getSimpleName() + " " + what + " " + SystemClock.uptimeMillis() + " film " + place()); }

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        FrameLayout root = new FrameLayout(this);
        SurfaceView film = new SurfaceView(this); film.getHolder().addCallback(this);
        count = new TextView(this); count.setTextSize(30); count.setTextColor(0xffffff00); count.setPadding(20, 60, 20, 20);
        root.addView(film); root.addView(count); setContentView(root); clock.post(tick); say("create");
    }
    @Override protected void onStart() { super.onStart(); say("start"); }
    @Override protected void onResume() { super.onResume(); say("resume"); play(true); }
    @Override protected void onPause() { super.onPause(); say("pause"); if (!keeps()) play(false); }
    @Override protected void onStop() { super.onStop(); say("stop"); play(false); }
    @Override protected void onDestroy() { super.onDestroy(); say("destroy"); clock.removeCallbacks(tick); if (player != null) player.release(); player = null; }

    boolean keeps() { return false; }
    void play(boolean on) { wanted = on; if (player != null) { if (on) player.start(); else player.pause(); } }

    @Override public void surfaceCreated(SurfaceHolder holder) {
        say("surface");
        try {
            if (player == null) {
                player = new MediaPlayer();
                // The media service may not open the shell's file itself.
                java.io.File own = new java.io.File(getCacheDir(), "clip.mp4");
                if (!own.exists()) try (java.io.FileInputStream in = new java.io.FileInputStream("/data/local/tmp/clip.mp4")) { java.nio.file.Files.copy(in, own.toPath()); }
                player.setDataSource(own.getPath());
                player.setLooping(true); player.prepare();
            }
            player.setDisplay(holder);
            if (wanted) player.start();
        } catch (Exception e) { Log.i("LABVID", "no film " + e); player = null; }
    }
    @Override public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) { }
    @Override public void surfaceDestroyed(SurfaceHolder holder) { say("surface gone"); if (player != null) player.setDisplay(null); }
}
