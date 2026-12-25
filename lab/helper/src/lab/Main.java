package lab;
import android.app.Activity;
import android.content.Intent;
import android.content.pm.*;
import android.graphics.Bitmap;
import android.graphics.drawable.Icon;
import android.os.Bundle;
import android.widget.TextView;
import java.util.Collections;
/** Shows which way it was opened. */
public class Main extends Activity {
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        String name = getApplicationInfo().loadLabel(getPackageManager()).toString(), a = getIntent().getAction();
        TextView t = new TextView(this); t.setTextSize(24); t.setPadding(60, 400, 60, 60);
        t.setText(name + " open via " + a + " " + getIntent().getDataString()); setContentView(t);
        Bitmap dot = Bitmap.createBitmap(96, 96, Bitmap.Config.ARGB_8888); dot.eraseColor(0xff3366aa);
        String label = name.endsWith("Target") ? "Zebra compose" : "Yonder " + name;
        getSystemService(ShortcutManager.class).setDynamicShortcuts(Collections.singletonList(
            new ShortcutInfo.Builder(this, "one").setShortLabel(label).setLongLabel(label)
                .setIcon(Icon.createWithBitmap(dot))
                .setIntent(new Intent(this, Main.class).setAction("SHORTCUT")).build()));
    }
}
