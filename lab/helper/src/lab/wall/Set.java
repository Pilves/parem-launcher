package lab.wall;

import android.app.*;
import android.content.*;
import android.graphics.Color;
import android.os.*;
import android.util.Log;

/** Sets a bundled picture as wallpaper and logs what Android says about it. */
public class Set extends BroadcastReceiver {
    static String hex(Color c) { return c == null ? "-" : String.format("%06x", c.toArgb() & 0xffffff); }

    static void report(Context context, String name, long ms) {
        WallpaperColors c = context.getSystemService(WallpaperManager.class).getWallpaperColors(WallpaperManager.FLAG_SYSTEM);
        int hints = -1;
        if (c != null && Build.VERSION.SDK_INT >= 31) hints = c.getColorHints();
        Log.i("LABWALL", name + " " + (c == null ? "none" : hex(c.getPrimaryColor()) + " " + hex(c.getSecondaryColor())
            + " " + hex(c.getTertiaryColor()) + " hints=" + hints + " lum=" + c.getPrimaryColor().luminance()) + " ms=" + ms);
    }

    @Override public void onReceive(final Context context, Intent intent) {
        final String name = intent.getStringExtra("n");
        final PendingResult result = goAsync();
        new Thread(() -> {
            long start = SystemClock.uptimeMillis();
            try {
                WallpaperManager manager = context.getSystemService(WallpaperManager.class);
                if ("stock".equals(name)) manager.clear(WallpaperManager.FLAG_SYSTEM);
                else if (!"look".equals(name)) manager.setStream(context.getAssets().open(name + ".png"), null, true, WallpaperManager.FLAG_SYSTEM);
                long set = SystemClock.uptimeMillis() - start;
                Thread.sleep(1200);
                report(context, name, set);
            } catch (Exception e) { Log.e("LABWALL", name + " failed", e); }
            result.finish();
        }).start();
    }
}
