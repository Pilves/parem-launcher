package lab.widgets;
import android.appwidget.*;
import android.content.Context;
import android.widget.RemoteViews;
public class Broken extends AppWidgetProvider {
    @Override public void onUpdate(Context c, AppWidgetManager m, int[] ids) {
        for (int id : ids) m.updateAppWidget(id, new RemoteViews(c.getPackageName(), R.layout.broken));
    }
}
