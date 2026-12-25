package lab;

import android.app.Activity;
import android.app.NotificationManager;
import android.content.Intent;
import android.os.Bundle;
import android.widget.TextView;

/** Says which notification opened it. Like most chat apps it then clears that notification if asked. */
public class Main extends Activity {
    @Override protected void onCreate(Bundle b) { super.onCreate(b); show(getIntent()); }
    @Override protected void onNewIntent(Intent i) { super.onNewIntent(i); show(i); }

    private void show(Intent i) {
        String title = i.getStringExtra("title");
        TextView t = new TextView(this);
        t.setTextSize(24); t.setPadding(60, 400, 60, 60);
        t.setText(title == null ? "Lab main page" : "Opened: " + title);
        setContentView(t);
        if (i.getBooleanExtra("read", false))
            getSystemService(NotificationManager.class).cancel(i.getIntExtra("id", 0));
    }
}
