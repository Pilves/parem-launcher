package lab;
import android.app.Activity;
import android.os.Bundle;
import android.widget.TextView;
public class Second extends Activity {
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        TextView t = new TextView(this); t.setTextSize(24); t.setPadding(60, 400, 60, 60); t.setText("Second screen"); setContentView(t);
    }
}
