package lab;

import android.app.Activity;
import android.os.Bundle;
import android.os.Process;
import android.widget.TextView;

/** Says which copy of which app was opened. */
public class Main extends Activity {
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        TextView t = new TextView(this);
        t.setTextSize(24); t.setPadding(60, 400, 60, 60);
        t.setText("Opened " + getPackageName() + " as user " + Process.myUid() / 100000);
        setContentView(t);
    }
}
