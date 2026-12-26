package lab;
import android.app.Activity;
import android.content.Intent;
import android.os.*;
import android.widget.TextView;
/** Opens a second screen after "second" seconds and closes itself then if "finish" is set. */
public class Main extends Activity {
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        TextView t = new TextView(this); t.setTextSize(24); t.setPadding(60, 400, 60, 60); t.setText("First screen"); setContentView(t);
        int s = getIntent().getIntExtra("second", -1); boolean finish = getIntent().getBooleanExtra("finish", false);
        if (b == null && s >= 0) new Handler(Looper.getMainLooper()).postDelayed(() -> {
            startActivity(new Intent(this, Second.class)); if (finish) finish();
        }, s * 1000L);
    }
}
