package lab.widgets;
import android.appwidget.*;
import android.content.Context;
import android.widget.RemoteViews;
public class NeedsSetup extends AppWidgetProvider {
    static void show(Context c, int id) {
        RemoteViews v = new RemoteViews(c.getPackageName(), R.layout.counter);
        v.setTextViewText(R.id.text, c.getSharedPreferences("setup", 0).getBoolean("" + id, false) ? "Setup finished" : "Setup missing");
        AppWidgetManager.getInstance(c).updateAppWidget(id, v);
    }
    @Override public void onUpdate(Context c, AppWidgetManager m, int[] ids) { for (int id : ids) show(c, id); }
    @Override public void onDeleted(Context c, int[] ids) { for (int id : ids) android.util.Log.i("LabWidget", "deleted setup " + id); }
}
