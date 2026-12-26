package lab.wall;

import android.app.WallpaperColors;
import android.content.*;
import android.graphics.*;
import android.service.wallpaper.WallpaperService;
import android.util.Log;
import android.view.SurfaceHolder;

/** A live wallpaper of one colour that can change its mind while it shows. */
public class Live extends WallpaperService {
    static int color = 0xff101418; static boolean tells = true;
    static final java.util.Set<E> engines = new java.util.HashSet<>();

    /** lab.wall/.Live$Say --es c ffffff --ez tells true */
    public static class Say extends BroadcastReceiver {
        @Override public void onReceive(Context c, Intent i) {
            if (i.hasExtra("c")) color = 0xff000000 | Integer.parseInt(i.getStringExtra("c"), 16);
            tells = i.getBooleanExtra("tells", true);
            Log.i("LABWALL", "live " + Integer.toHexString(color) + " tells=" + tells + " engines=" + engines.size());
            for (E e : engines) { e.draw(); for (int n = i.getIntExtra("times", 1); n > 0; n--) e.notifyColorsChanged(); }
        }
    }

    class E extends Engine {
        @Override public void onCreate(SurfaceHolder h) { super.onCreate(h); engines.add(this); }
        @Override public void onDestroy() { engines.remove(this); super.onDestroy(); }
        @Override public void onSurfaceChanged(SurfaceHolder h, int f, int w, int hh) { draw(); }
        @Override public void onSurfaceRedrawNeeded(SurfaceHolder h) { draw(); }
        @Override public WallpaperColors onComputeColors() {
            if (!tells) return null;
            Bitmap b = Bitmap.createBitmap(16, 16, Bitmap.Config.ARGB_8888); b.eraseColor(color);
            return WallpaperColors.fromBitmap(b);
        }
        void draw() {
            try { Canvas c = getSurfaceHolder().lockCanvas(); if (c != null) { c.drawColor(color); getSurfaceHolder().unlockCanvasAndPost(c); } }
            catch (Exception e) { Log.e("LABWALL", "draw", e); }
        }
    }

    @Override public Engine onCreateEngine() { return new E(); }
}
