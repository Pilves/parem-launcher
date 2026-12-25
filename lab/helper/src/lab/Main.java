package lab;

import android.app.Activity;
import android.graphics.Color;
import android.os.Bundle;
import android.widget.LinearLayout;
import android.widget.TextView;

/** Bright bars, so gray is easy to see. */
public class Main extends Activity {
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        LinearLayout box = new LinearLayout(this); box.setOrientation(1); box.setPadding(60, 300, 60, 300);
        TextView t = new TextView(this); t.setTextSize(28); t.setText("Inside " + getApplicationInfo().loadLabel(getPackageManager())); box.addView(t);
        for (int c : new int[] {Color.RED, Color.GREEN, Color.BLUE, Color.YELLOW}) {
            TextView v = new TextView(this); v.setBackgroundColor(c); box.addView(v, new LinearLayout.LayoutParams(-1, 160));
        }
        setContentView(box);
    }
}
