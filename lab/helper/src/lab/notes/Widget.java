package lab.notes;
import android.appwidget.*;
import android.content.Context;
import android.widget.RemoteViews;
public class Widget extends AppWidgetProvider {
  @Override public void onUpdate(Context c, AppWidgetManager m, int[] ids) {
    for (int id : ids) {
      RemoteViews v = new RemoteViews(c.getPackageName(), R.layout.board);
      v.setTextViewText(R.id.text, "LAB BOARD " + id);
      m.updateAppWidget(id, v);
    }
  }
}
