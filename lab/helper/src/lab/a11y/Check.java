package lab.a11y;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import java.util.ArrayList;
import java.util.Arrays;

public class Check extends Activity {
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        Intent i = new Intent();
        i.putStringArrayListExtra("availableVoices", new ArrayList<>(Arrays.asList("eng-USA")));
        i.putStringArrayListExtra("unavailableVoices", new ArrayList<>());
        setResult(1, i);
        finish();
    }
}
