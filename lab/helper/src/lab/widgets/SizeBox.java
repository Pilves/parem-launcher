package lab.widgets;
import android.appwidget.*;
import android.content.Context;
import android.os.Bundle;
import android.widget.RemoteViews;
public class SizeBox extends AppWidgetProvider {
    static void show(Context c, AppWidgetManager m, int id) {
        Bundle o = m.getAppWidgetOptions(id);
        String s = "#" + id + " " + o.getInt("appWidgetMinWidth") + "-" + o.getInt("appWidgetMaxWidth") + " x " + o.getInt("appWidgetMinHeight") + "-" + o.getInt("appWidgetMaxHeight");
        android.util.Log.i("LabWidget", "size " + s);
        RemoteViews v = new RemoteViews(c.getPackageName(), R.layout.size);
        v.setTextViewText(R.id.text, s); m.updateAppWidget(id, v);
    }
    @Override public void onUpdate(Context c, AppWidgetManager m, int[] ids) { for (int id : ids) show(c, m, id); }
    @Override public void onAppWidgetOptionsChanged(Context c, AppWidgetManager m, int id, Bundle o) { show(c, m, id); }
    @Override public void onDeleted(Context c, int[] ids) { for (int id : ids) android.util.Log.i("LabWidget", "deleted size " + id); }
}
