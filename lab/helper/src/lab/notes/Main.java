package lab.notes;
public class Main extends android.app.Activity {
  @Override public void onCreate(android.os.Bundle b) {
    super.onCreate(b);
    android.widget.TextView t = new android.widget.TextView(this);
    t.setText("Lab Notes is open"); t.setTextSize(24); t.setPadding(60, 200, 60, 60);
    setContentView(t);
  }
}
