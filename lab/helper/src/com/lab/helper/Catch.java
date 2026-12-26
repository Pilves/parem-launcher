package com.lab.helper;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.widget.TextView;
import org.json.JSONObject;

/** Shows and remembers whatever another app hands over. */
public class Catch extends Activity {
    static volatile JSONObject last;

    @Override protected void onCreate(Bundle state) { super.onCreate(state); }
    @Override protected void onResume() { super.onResume(); keep(getIntent()); }
    @Override protected void onNewIntent(Intent intent) { super.onNewIntent(intent); setIntent(intent); }

    private void keep(Intent intent) {
        JSONObject o = new JSONObject();
        try {
            o.put("to", getClass().getSimpleName());
            o.put("action", String.valueOf(intent.getAction()));
            Uri data = intent.getData();
            if (data != null) {
                o.put("data", data.toString());
                o.put("ssp", data.getSchemeSpecificPart());
                if (data.getFragment() != null) o.put("fragment", data.getFragment());
                if (data.isHierarchical() && data.getQueryParameter("q") != null) o.put("q", data.getQueryParameter("q"));
            }
            JSONObject extras = new JSONObject();
            if (intent.getExtras() != null) for (String key : intent.getExtras().keySet()) {
                Object value = intent.getExtras().get(key);
                extras.put(key, value instanceof Number || value instanceof Boolean ? value : String.valueOf(value));
            }
            o.put("extras", extras);
        } catch (Exception e) { try { o.put("error", e.toString()); } catch (Exception ignored) { } }
        last = o;
        TextView view = new TextView(this);
        view.setTextSize(20);
        view.setPadding(40, 200, 40, 40);
        view.setText(o.toString());
        setContentView(view);
    }
}
