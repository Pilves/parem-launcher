package lab.widgets;
import android.app.Activity;
import android.appwidget.AppWidgetManager;
import android.content.Intent;
import android.os.Bundle;
import android.widget.Button;
import android.widget.LinearLayout;
public class Setup extends Activity {
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        final int id = getIntent().getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, 0);
        setResult(RESULT_CANCELED, new Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id));
        LinearLayout all = new LinearLayout(this);
        all.setOrientation(LinearLayout.VERTICAL); all.setPadding(60, 400, 60, 60);
        Button done = new Button(this); done.setText("Finish setup");
        done.setOnClickListener(v -> {
            getSharedPreferences("setup", 0).edit().putBoolean("" + id, true).commit();
            NeedsSetup.show(this, id);
            setResult(RESULT_OK, new Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id)); finish();
        });
        Button no = new Button(this); no.setText("Cancel setup"); no.setOnClickListener(v -> finish());
        all.addView(done); all.addView(no); setContentView(all);
    }
}
