package lab.wall;

import android.app.*;
import android.graphics.*;
import android.os.*;
import android.util.Log;
import android.view.*;
import android.widget.*;

/** Sample labels over the wallpaper: tone and scrim follow the colours Android reports. */
public class Proto extends Activity {
    boolean light = true; int scrim; float dp;

    void rule() {
        WallpaperColors c = getSystemService(WallpaperManager.class).getWallpaperColors(WallpaperManager.FLAG_SYSTEM);
        if (c == null) return;
        boolean told = Build.VERSION.SDK_INT >= 31; int hints = told ? c.getColorHints() : 0;
        if ((hints & 1) != 0) { light = false; return; }
        double min = 1, max = 0; int n = 0;
        for (Color x : new Color[] {c.getPrimaryColor(), c.getSecondaryColor(), c.getTertiaryColor()}) {
            if (x == null) continue;
            n++; min = Math.min(min, x.luminance()); max = Math.max(max, x.luminance());
        }
        boolean night = (hints & 2) != 0;
        light = night || c.getPrimaryColor().luminance() < 0.45;
        if ((light ? max > 0.18 : min < 0.18) || (told && n > 1 && !night)) scrim = light ? 0x80000000 : 0x66ffffff;
    }

    void label(FrameLayout root, String text, float sp, int top, boolean thin, boolean soft) {
        TextView v = new TextView(this);
        v.setText(text); v.setTextSize(sp); v.setTypeface(Typeface.create(thin ? "sans-serif-light" : "sans-serif", Typeface.NORMAL));
        v.setTextColor(light ? (soft ? 0xffb9b4aa : 0xffece9e3) : (soft ? 0xff56534c : 0xff1c1b18));
        v.setShadowLayer(2 * dp, 0, 0.5f * dp, light ? 0xcc000000 : 0x99ffffff);
        FrameLayout.LayoutParams p = new FrameLayout.LayoutParams(-2, -2); p.leftMargin = (int) (20 * dp); p.topMargin = (int) (top * dp);
        root.addView(v, p);
    }

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        dp = getResources().getDisplayMetrics().density; rule();
        Log.i("LABWALL", "proto " + (light ? "light" : "dark") + " scrim=" + Integer.toHexString(scrim));
        getWindow().getDecorView().setSystemUiVisibility(0x700 | (light ? 0 : 0x2010));
        FrameLayout root = new FrameLayout(this); root.setBackgroundColor(scrim);
        label(root, "9:41", 64, 60, true, false); label(root, "Fri, 25 Dec", 18, 146, false, false);
        label(root, "1 held", 16, 180, false, false); label(root, "Make Parem your home screen", 16, 216, false, false);
        label(root, "Widget unavailable", 16, 400, false, false); label(root, "Settings", 28, 500, true, false);
        label(root, "Add shortcut", 28, 556, true, true); label(root, "Swipe up for apps", 15, 800, false, false);
        setContentView(root);
    }
}
