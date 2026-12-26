package lab.finder;

/** A search app without a launcher icon. Shows the words it was given. */
public class Find extends android.app.Activity {
    @Override protected void onResume() {
        super.onResume();
        android.widget.TextView text = new android.widget.TextView(this);
        text.setText("Finder got [" + getIntent().getStringExtra("query") + "]"); text.setTextSize(30); text.setPadding(60, 300, 60, 60);
        setContentView(text);
    }
    @Override protected void onNewIntent(android.content.Intent intent) { super.onNewIntent(intent); setIntent(intent); }
}
