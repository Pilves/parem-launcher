package lab.home;

/** The smallest possible home screen: one line of text over the wallpaper. */
public class Home extends android.app.Activity {
    @Override protected void onCreate(android.os.Bundle state) {
        super.onCreate(state);
        android.widget.TextView text = new android.widget.TextView(this);
        text.setText("Plain home"); text.setTextSize(40); text.setPadding(60, 300, 60, 60);
        setContentView(text);
    }
}
