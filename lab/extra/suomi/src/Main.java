package lab.suomi;

/** Stands in for an app with three digits in its name. It does nothing. */
public class Main extends android.app.Activity {
    @Override protected void onCreate(android.os.Bundle state) {
        super.onCreate(state);
        android.widget.TextView text = new android.widget.TextView(this);
        text.setText("Stub app with digits in its name"); text.setTextSize(30); text.setPadding(60, 300, 60, 60);
        setContentView(text);
    }
}
