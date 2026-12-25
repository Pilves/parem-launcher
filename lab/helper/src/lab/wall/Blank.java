package lab.wall;

import android.app.Activity;
import android.os.Bundle;

/** Only the wallpaper, drawn behind the bars like a launcher. */
public class Blank extends Activity {
    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        getWindow().getDecorView().setSystemUiVisibility(0x700);
    }
}
